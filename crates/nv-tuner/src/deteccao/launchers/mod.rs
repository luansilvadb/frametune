//! Scanners de bibliotecas de jogos.
//!
//! Cada scanner é independente: erro ou pânico em um vira [`FalhaScanner`] no
//! relatório e não impede os demais.

pub mod epic;
pub mod generico;
pub mod por_registro;
pub mod riot;
pub mod steam;
pub mod steam_appinfo;
pub mod xbox;

mod dados;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher, deduplicar};
use crate::deteccao::registro::{self, EntradaDesinstalacao};

/// `%ProgramData%` (padrão `C:\ProgramData`).
pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

/// Falha de um scanner específico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FalhaScanner {
    pub launcher: Launcher,
    pub erro: String,
}

/// Resultado da varredura de todas as bibliotecas.
#[derive(Debug, Clone, Default)]
pub struct RelatorioVarredura {
    /// Jogos deduplicados por pasta canônica.
    pub jogos: Vec<DetectedGame>,
    pub falhas: Vec<FalhaScanner>,
    /// O que não deu para ler e pode esconder um jogo. O app não usa; quem
    /// precisa saber que um jogo não está instalado, sim.
    pub lacunas: Vec<String>,
}

/// Resultado de um scanner: jogos ou erro em texto.
pub(crate) type Resultado = Result<Vec<DetectedGame>, String>;

/// Dados compartilhados por todos os scanners de uma varredura.
pub(crate) struct Contexto {
    /// Chaves de desinstalação do Windows (lidas uma vez).
    pub entradas: Vec<EntradaDesinstalacao>,
    /// `%ProgramData%`.
    pub program_data: PathBuf,
    pub lacunas: Lacunas,
    /// Entradas classificadas por publisher, calculadas na primeira consulta.
    por_publisher: OnceLock<Vec<DetectedGame>>,
}

impl Contexto {
    pub fn new(
        entradas: Vec<EntradaDesinstalacao>,
        program_data: PathBuf,
        lacunas: Lacunas,
    ) -> Self {
        Self {
            entradas,
            program_data,
            lacunas,
            por_publisher: OnceLock::new(),
        }
    }

    /// [`por_registro::classificar_publisher`] sobre todas as entradas, uma vez só.
    pub fn por_publisher(&self) -> &[DetectedGame] {
        self.por_publisher.get_or_init(|| {
            self.entradas
                .iter()
                .filter_map(|e| por_registro::classificar_publisher(e, &self.lacunas))
                .collect()
        })
    }
}

/// Um scanner de biblioteca de jogos.
pub(crate) trait Scanner: Sync {
    fn launcher(&self) -> Launcher;
    fn varrer(&self, ctx: &Contexto) -> Resultado;
}

/// Scanner definido por uma função.
struct PorFuncao(Launcher, fn(&Contexto) -> Resultado);

impl Scanner for PorFuncao {
    fn launcher(&self) -> Launcher {
        self.0
    }
    fn varrer(&self, ctx: &Contexto) -> Resultado {
        (self.1)(ctx)
    }
}

/// Ponto único de registro dos scanners.
///
/// A ordem da tabela é a ordem em que os resultados são juntados e deve seguir
/// [`Launcher::prioridade`].
static SCANNERS: &[&dyn Scanner] = &[
    &PorFuncao(Launcher::Steam, |c| steam::varrer(&c.lacunas)),
    &PorFuncao(Launcher::Riot, |c| {
        riot::varrer_em(&c.program_data, &c.lacunas)
    }),
    &PorFuncao(Launcher::Epic, |c| {
        epic::varrer_em(&c.program_data, &c.lacunas)
    }),
    &PorFuncao(Launcher::Gog, |c| por_registro::gog(&c.lacunas)),
    &PorFuncao(Launcher::Ubisoft, |c| por_registro::ubisoft(&c.lacunas)),
    &PorFuncao(Launcher::Ea, por_registro::ea_ctx),
    &PorFuncao(Launcher::BattleNet, por_registro::battlenet_ctx),
    &PorFuncao(Launcher::Xbox, |c| xbox::varrer(&c.lacunas)),
    &PorFuncao(Launcher::Generico, |c| {
        generico::varrer(&c.entradas, &c.lacunas)
    }),
];

/// Último componente do caminho (nome da pasta), ou vazio.
pub(crate) fn ultimo_componente(p: &Path) -> String {
    p.components()
        .next_back()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Roda um scanner isolando pânico; o erro vira texto.
fn rodar(
    f: impl FnOnce() -> Result<Vec<DetectedGame>, String>,
) -> Result<Vec<DetectedGame>, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err("pânico no scanner".into()))
}

fn acumular(
    launcher: Launcher,
    r: Result<Vec<DetectedGame>, String>,
    jogos: &mut Vec<DetectedGame>,
    falhas: &mut Vec<FalhaScanner>,
) {
    match r {
        Ok(v) => jogos.extend(v),
        Err(erro) => falhas.push(FalhaScanner { launcher, erro }),
    }
}

/// Executa todos os scanners em paralelo (ordem da lista = prioridade na
/// deduplicação; os resultados são juntados nessa ordem).
pub fn varrer_tudo() -> RelatorioVarredura {
    let mut jogos = Vec::new();
    let mut falhas = Vec::new();
    let lacunas = Lacunas::default();
    let entradas = catch_unwind(AssertUnwindSafe(|| {
        registro::entradas_desinstalacao(&lacunas)
    }))
    .unwrap_or_else(|_| {
        lacunas.anotar("chaves de desinstalação", "pânico na leitura");
        Vec::new()
    });
    let ctx = Contexto::new(entradas, program_data(), lacunas);

    std::thread::scope(|s| {
        let ctx = &ctx;
        let tarefas: Vec<_> = SCANNERS
            .iter()
            .map(|sc| (sc.launcher(), s.spawn(move || rodar(|| sc.varrer(ctx)))))
            .collect();
        for (l, t) in tarefas {
            let r = t.join().unwrap_or_else(|_| Err("pânico no scanner".into()));
            acumular(l, r, &mut jogos, &mut falhas);
        }
    });

    // Pastas que não existem mais (desinstalação incompleta) são descartadas.
    jogos.retain(|j| ctx.lacunas.pasta_existe(&j.pasta));
    RelatorioVarredura {
        jogos: deduplicar(jogos),
        falhas,
        lacunas: ctx.lacunas.tomar(),
    }
}

//! Portão único de gravação no DRS (T-02; F1-06 e F1-07).
//!
//! Toda chamada que altera o driver (`criar_perfil`, `criar_aplicacao`,
//! `gravar_setting`, `remover_setting`, `salvar`) exige uma [`Licenca`], e a
//! única forma de obter uma é [`Portao::verificar`], que lista os processos
//! (só por nome, `TH32CS_SNAPPROCESS`, sem abrir handle) **no momento** da
//! verificação. O motor guarda o [`DriverStore`](crate::DriverStore) dentro
//! de [`Guardado`], que só dá acesso mutável mediante a licença: gravar sem
//! passar pelo portão não compila.
//!
//! Conjunto vigiado = exes dos jogos detectados ([`Portao::vigiar_jogos`]) +
//! exes e processos protegidos da base curada
//! ([`nvt_core::BaseJogos::processos_vigiados`]) +
//! [`nvt_detect::ANTICHEAT_SO_DURANTE_JOGO`] + os exes que podem ser um jogo
//! instalado ([`Portao::vigiar_candidatos`]). Comparação sem diferenciar
//! maiúsculas. Falso positivo por nome só adia.
//!
//! Enquanto a pasta de um jogo não identificado não puder ser listada, a lista
//! vigiada está incompleta: [`Portao::reter`] fecha o portão (P24).

use std::fmt;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use nvt_core::BaseJogos;
use nvt_detect::{ANTICHEAT_SO_DURANTE_JOGO, FonteProcessos, ProcessosDoSistema};

/// Marcador posto em [`Adiamento::processos`] quando a lista de processos não
/// pôde ser lida (falha fechada; nenhum nome de processo é exposto).
pub const LISTA_INDISPONIVEL: &str = "lista de processos indisponível";

/// Como [`LISTA_INDISPONIVEL`], com o portão retido ([`Portao::reter`]).
pub const JOGO_NAO_IDENTIFICADO: &str = "jogo instalado ainda não identificado";

/// Gravação recusada pelo portão: há processo vigiado em execução ou a lista
/// de processos não pôde ser lida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adiamento {
    /// Processos vigiados em execução (grafia da lista vigiada, sem
    /// repetição) ou, com `lista_indisponivel`, só [`LISTA_INDISPONIVEL`] ou
    /// [`JOGO_NAO_IDENTIFICADO`].
    pub processos: Vec<String>,
    /// Desde quando (segundos Unix) o portão adia sem interrupção.
    pub desde_unix: u64,
    /// A lista de processos não pôde ser lida ou a de jogos está incompleta:
    /// não se sabe o que está aberto.
    pub lista_indisponivel: bool,
}

impl fmt::Display for Adiamento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.lista_indisponivel {
            let motivo = self.processos.first();
            let motivo = motivo.map_or(LISTA_INDISPONIVEL, String::as_str);
            return write!(f, "gravação adiada: {motivo}");
        }
        write!(
            f,
            "gravação adiada: processo(s) de jogo em execução ({})",
            self.processos.join(", ")
        )
    }
}

/// Autorização de uma operação de gravação. Só [`Portao::verificar`] a cria;
/// não é `Clone` nem `Copy`.
#[derive(Debug)]
pub struct Licenca {
    _privado: (),
}

/// Valor que só dá acesso mutável com uma [`Licenca`] (leitura livre por
/// `Deref`).
#[derive(Debug)]
pub(crate) struct Guardado<S>(S);

impl<S> Guardado<S> {
    pub(crate) fn new(s: S) -> Self {
        Self(s)
    }

    /// Acesso para gravar: exige a licença do portão.
    pub(crate) fn escrita(&mut self, _licenca: &Licenca) -> &mut S {
        &mut self.0
    }
}

impl<S> Deref for Guardado<S> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.0
    }
}

struct Interno {
    fonte: Box<dyn FonteProcessos + Send + Sync>,
    exes_jogos: Mutex<Vec<String>>,
    candidatos: Mutex<Vec<String>>,
    retido: AtomicBool,
    jogos_incompletos: AtomicBool,
    /// Início do adiamento atual (segundos Unix); 0 = nenhum.
    desde: AtomicU64,
}

/// Portão de gravação, com a fonte de processos injetável. Clonar
/// compartilha a fonte, a lista de jogos e o início do adiamento (o serviço
/// recria o motor a cada ciclo e passa o mesmo portão).
#[derive(Clone)]
pub struct Portao(Arc<Interno>);

impl fmt::Debug for Portao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Portao")
            .field("exes_jogos", &self.exes_jogos())
            .field("retido", &self.retido())
            .field("desde", &self.0.desde.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Default for Portao {
    /// Portão sobre os processos do sistema.
    fn default() -> Self {
        Self::do_sistema()
    }
}

fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_secs().max(1))
}

impl Portao {
    /// Portão sobre a fonte de processos dada (testes: `ProcessosFalsos` ou
    /// uma fonte compartilhada que muda durante o teste).
    pub fn new(fonte: impl FonteProcessos + Send + Sync + 'static) -> Self {
        Self(Arc::new(Interno {
            fonte: Box::new(fonte),
            exes_jogos: Mutex::new(Vec::new()),
            candidatos: Mutex::new(Vec::new()),
            retido: AtomicBool::new(false),
            jogos_incompletos: AtomicBool::new(false),
            desde: AtomicU64::new(0),
        }))
    }

    /// Portão sobre os processos do sistema (`TH32CS_SNAPPROCESS`).
    pub fn do_sistema() -> Self {
        Self::new(ProcessosDoSistema)
    }

    /// Troca a lista de exes dos jogos detectados (vazios são ignorados).
    pub fn vigiar_jogos<'a>(&self, exes: impl IntoIterator<Item = &'a str>) {
        let mut v: Vec<String> = Vec::new();
        for e in exes {
            if !e.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(e)) {
                v.push(e.to_owned());
            }
        }
        *self
            .0
            .exes_jogos
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = v;
    }

    /// Exes dos jogos detectados vigiados.
    pub fn exes_jogos(&self) -> Vec<String> {
        self.0
            .exes_jogos
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Troca a lista de exes também vigiados por poderem ser um jogo instalado
    /// (não entram em [`Portao::exes_jogos`]).
    pub fn vigiar_candidatos<'a>(&self, exes: impl IntoIterator<Item = &'a str>) {
        *self
            .0
            .candidatos
            .lock()
            .unwrap_or_else(PoisonError::into_inner) =
            exes.into_iter().map(str::to_owned).collect();
    }

    /// Fecha (ou reabre) o portão enquanto há jogo não identificado cuja pasta
    /// não foi listada: sem os nomes, a lista de processos não diz se está
    /// aberto. Quem retém é quem solta.
    pub fn reter(&self, sim: bool) {
        self.0.retido.store(sim, Ordering::Release);
    }

    /// O portão está retido ([`Portao::reter`])?
    pub fn retido(&self) -> bool {
        self.0.retido.load(Ordering::Acquire)
    }

    /// Marca que a lista de jogos ainda vai mudar: há um não identificado, mesmo
    /// que vigiado. Não fecha o portão.
    pub fn marcar_jogos_incompletos(&self, sim: bool) {
        self.0.jogos_incompletos.store(sim, Ordering::Release);
    }

    /// Ver [`Portao::marcar_jogos_incompletos`].
    pub fn jogos_incompletos(&self) -> bool {
        self.0.jogos_incompletos.load(Ordering::Acquire)
    }

    /// Há processo vigiado em execução, ou a lista não pôde ser lida? Não
    /// depende de [`Portao::reter`].
    pub fn jogo_aberto(&self, base: &BaseJogos) -> bool {
        let vigiados = self.vigiados(base, &[]);
        self.0.fonte.ler().map_or(true, |ps| {
            !nvt_detect::em_execucao(&ps, &vigiados).is_empty()
        })
    }

    /// Conjunto vigiado: jogos detectados, `extras`, candidatos, base curada e
    /// anticheats que só existem durante o jogo.
    pub fn vigiados(&self, base: &BaseJogos, extras: &[&str]) -> Vec<String> {
        let mut v = self.exes_jogos();
        let mut somar = |n: &str| {
            if !n.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                v.push(n.to_owned());
            }
        };
        for e in extras {
            somar(e);
        }
        let candidatos = self
            .0
            .candidatos
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for e in candidatos.iter() {
            somar(e);
        }
        for p in base.processos_vigiados() {
            somar(&p);
        }
        for p in ANTICHEAT_SO_DURANTE_JOGO {
            somar(p);
        }
        v
    }

    /// Consulta a lista de processos agora. Livre: devolve a [`Licenca`].
    /// Com processo vigiado em execução, lista ilegível (falha fechada) ou
    /// portão retido: [`Adiamento`].
    pub fn verificar(&self, base: &BaseJogos, extras: &[&str]) -> Result<Licenca, Adiamento> {
        let vigiados = self.vigiados(base, extras);
        let (rodando, lista_indisponivel) = match self.0.fonte.ler() {
            Ok(ps) => match nvt_detect::em_execucao(&ps, &vigiados) {
                abertos if abertos.is_empty() && self.retido() => {
                    (vec![JOGO_NAO_IDENTIFICADO.to_owned()], true)
                }
                abertos => (abertos, false),
            },
            Err(_) => (vec![LISTA_INDISPONIVEL.to_owned()], true),
        };
        if rodando.is_empty() {
            self.0.desde.store(0, Ordering::Relaxed);
            return Ok(Licenca { _privado: () });
        }
        let agora = agora_unix();
        let desde =
            match self
                .0
                .desde
                .compare_exchange(0, agora, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => agora,
                Err(anterior) => anterior,
            };
        Err(Adiamento {
            processos: rodando,
            desde_unix: desde,
            lista_indisponivel,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use nvt_detect::ProcessosFalsos;

    #[test]
    fn conjunto_vigiado_e_adiamento() {
        let base = BaseJogos::embutida().unwrap();
        let p = Portao::new(ProcessosFalsos::com_nomes(&["explorer.exe", "JOGO.EXE"]));
        assert!(p.verificar(&base, &[]).is_ok(), "jogo ainda não vigiado");
        p.vigiar_jogos(["jogo.exe", "", "Jogo.exe"]);
        assert_eq!(p.exes_jogos(), ["jogo.exe"]);
        let a = p.verificar(&base, &[]).unwrap_err();
        assert_eq!(a.processos, ["jogo.exe"]);
        let b = p.verificar(&base, &[]).unwrap_err();
        assert_eq!(
            a.desde_unix, b.desde_unix,
            "o início do adiamento se mantém"
        );
        let v = p.vigiados(&base, &["extra.exe"]);
        assert!(v.iter().any(|x| x == "extra.exe"));
        assert!(v.iter().any(|x| x == "cs2.exe"), "base curada vigiada");
        assert!(v.iter().any(|x| x == "EasyAntiCheat_EOS.exe"));
        assert!(!v.iter().any(|x| x.eq_ignore_ascii_case("vgc.exe")));
    }

    #[test]
    fn lista_ilegivel_adia_sem_nomes() {
        let base = BaseJogos::embutida().unwrap();
        let p = Portao::new(ProcessosFalsos::falhando());
        let a = p.verificar(&base, &[]).unwrap_err();
        assert!(a.lista_indisponivel);
        assert_eq!(a.processos, [LISTA_INDISPONIVEL]);
        assert!(a.desde_unix > 0);
        assert!(a.to_string().contains(LISTA_INDISPONIVEL));
    }

    #[test]
    fn retido_adia_sem_processo_e_o_candidato_aberto_vence() {
        let base = BaseJogos::embutida().unwrap();
        let p = Portao::new(ProcessosFalsos::com_nomes(&["Indie.exe"]));
        p.reter(true);
        let a = p.verificar(&base, &[]).unwrap_err();
        assert!(a.lista_indisponivel);
        assert_eq!(a.processos, [JOGO_NAO_IDENTIFICADO]);
        assert!(a.to_string().contains(JOGO_NAO_IDENTIFICADO));
        assert!(!p.jogo_aberto(&base), "retido não é jogo aberto");
        p.vigiar_candidatos(["indie.exe"]);
        assert!(p.jogo_aberto(&base));
        let a = p.clone().verificar(&base, &[]).unwrap_err();
        assert_eq!(a.processos, ["indie.exe"]);
        assert!(!a.lista_indisponivel);
        p.reter(false);
        assert!(
            p.verificar(&base, &[]).is_err(),
            "o candidato segue vigiado"
        );
        assert!(p.exes_jogos().is_empty());
        p.vigiar_candidatos([]);
        assert!(p.verificar(&base, &[]).is_ok());
    }

    #[test]
    fn anticheat_e_base_adiam_sem_jogo_detectado() {
        let base = BaseJogos::embutida().unwrap();
        for nome in ["beservice_x64.exe", "CS2.exe"] {
            let p = Portao::new(ProcessosFalsos::com_nomes(&[nome]));
            assert!(p.verificar(&base, &[]).is_err(), "{nome}");
        }
        let p = Portao::new(ProcessosFalsos::com_nomes(&["vgc.exe"]));
        assert!(
            p.verificar(&base, &[]).is_ok(),
            "Vanguard roda desde o boot"
        );
    }
}

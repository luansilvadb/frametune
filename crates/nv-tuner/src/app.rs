//! O app: junta estado, detecção, motor e driver. Usado pela janela e pelo
//! `nv-tuner --aplicar` (tarefa agendada no logon).
//!
//! Cada operação abre a NVAPI e uma sessão nova do driver e as fecha no fim.
//! Com jogo ou anticheat aberto, nada é gravado.
//!
//! A tela (taxa de atualização e faixa dinâmica, [`motor::tela`]) só é
//! ajustada pela janela, na sessão do usuário: a tarefa do logon roda como
//! SYSTEM, sem acesso aos modos de vídeo.

use std::path::PathBuf;

use nvt_drs::NvApi;

use crate::motor::sistema::{self, AjusteSistema, SistemaReal};
use crate::motor::tela::{self, Tela, TelaReal};
use crate::motor::varredura::{self, Varredura};
use crate::motor::{self, Diff, DrsReal, Estado, Resultado};
use crate::nucleo::{BaseJogos, ConjuntoRegras, Orientacao, Preferences};

/// Por que uma operação não gravou nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// Jogos ou anticheats abertos (ou lista de processos indisponível).
    JogoAberto(Vec<String>),
    /// Driver NVIDIA ausente, sem GPU ou erro da NVAPI.
    Driver(String),
    /// O app está desligado (depois do Desfazer tudo).
    Desligado,
    Outro(String),
}

impl std::fmt::Display for Recusa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::JogoAberto(j) => write!(f, "jogo aberto: {}", j.join(", ")),
            Self::Driver(e) => write!(f, "driver NVIDIA: {e}"),
            Self::Desligado => f.write_str("os ajustes estão desligados"),
            Self::Outro(e) => f.write_str(e),
        }
    }
}

/// Um jogo como a tela mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JogoPainel {
    pub nome: String,
    /// Ajustes do plano no perfil do jogo.
    pub ajustes: usize,
    /// Desses, quantos o driver ainda não tem.
    pub pendentes: usize,
    pub orientacoes: Vec<Orientacao>,
    /// Ícone oficial (`.ico`, `.jpg` ou `.png`); `None` = a tela mostra a sigla.
    pub icone: Option<Vec<u8>>,
}

/// O que a tela mostra.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Painel {
    pub ligado: bool,
    pub preferencias: Preferences,
    /// GPU e driver, ex.: "turing · driver 621.40".
    pub gpu: Option<String>,
    /// Ajustes do plano no perfil global.
    pub ajustes_globais: usize,
    /// Desses, quantos o driver ainda não tem.
    pub pendentes_globais: usize,
    /// Ajustes que o driver ainda não tem (global + jogos + reversões + tela).
    pub pendentes: usize,
    /// Ajustes de tela pendentes, já descritos.
    pub tela: Vec<String>,
    /// Ajustes do Windows pendentes (e os que voltam ao original), descritos.
    pub sistema: Vec<String>,
    pub jogos: Vec<JogoPainel>,
    /// Jogos abertos agora.
    pub abertos: Vec<String>,
    /// O driver não pôde ser lido.
    pub erro_driver: Option<String>,
    /// Avisos de detecção e do estado.
    pub avisos: Vec<String>,
}

/// Estado carregado e regras embutidas.
pub struct App {
    regras: ConjuntoRegras,
    base: BaseJogos,
    caminho: PathBuf,
    pub estado: Estado,
    aviso_estado: Option<String>,
}

impl App {
    /// Carrega regras embutidas e o estado do disco.
    pub fn carregar() -> Result<Self, String> {
        Self::com_caminho(motor::estado::caminho_estado())
    }

    pub fn com_caminho(caminho: PathBuf) -> Result<Self, String> {
        let regras = ConjuntoRegras::embutido().map_err(|e| e.to_string())?;
        let base = BaseJogos::embutida().map_err(|e| e.to_string())?;
        let (estado, aviso_estado) = Estado::carregar(&caminho);
        Ok(Self {
            regras,
            base,
            caminho,
            estado,
            aviso_estado,
        })
    }

    fn persistir(&self) -> Result<(), String> {
        self.estado.salvar(&self.caminho)
    }

    /// Lê tudo (driver, jogos) sem gravar.
    pub fn painel(&self) -> Painel {
        let v = varredura::varrer(&self.base);
        let mut p = Painel {
            ligado: self.estado.ligado,
            preferencias: self.estado.preferencias.clone(),
            abertos: v.abertos.clone(),
            avisos: v.avisos.clone(),
            ..Painel::default()
        };
        p.avisos.extend(self.aviso_estado.clone());
        match self
            .com_driver(|d| motor::planejar(d, &self.regras, &self.base, &self.estado, &v.jogos))
        {
            Ok(diff) => {
                preencher(&mut p, &diff);
                match sistema::planejar(
                    &SistemaReal::new(true),
                    &diff.plano,
                    &self.regras.catalogo,
                    &diff.jogos,
                    &self.estado,
                    diff.capacidades.hags,
                ) {
                    Ok((ajustes, reverter)) => {
                        p.sistema = ajustes
                            .iter()
                            .map(AjusteSistema::descricao)
                            .chain(
                                reverter
                                    .iter()
                                    .map(|o| format!("{}: volta ao original", o.local.descricao())),
                            )
                            .collect();
                        p.pendentes += p.sistema.len();
                    }
                    Err(e) => p.avisos.push(format!("ajustes do Windows: {e}")),
                }
                for j in &mut p.jogos {
                    j.icone = v
                        .jogos
                        .iter()
                        .find(|e| e.nome == j.nome)
                        .and_then(|e| e.icone.clone());
                }
            }
            Err(e) => p.erro_driver = Some(e.to_string()),
        }
        if let Ok(api) = NvApi::load() {
            if let Some(l) = TelaReal::new(&api).ler() {
                p.tela = tela::planejar(&l).iter().map(|a| a.descricao()).collect();
                p.pendentes += p.tela.len();
            }
        }
        p
    }

    fn com_driver<T>(
        &self,
        f: impl FnOnce(&mut DrsReal<'_>) -> Result<T, String>,
    ) -> Result<T, Recusa> {
        let api = NvApi::load().map_err(|e| Recusa::Driver(e.to_string()))?;
        let mut d = DrsReal::abrir(&api).map_err(|e| Recusa::Driver(e.to_string()))?;
        f(&mut d).map_err(Recusa::Outro)
    }

    /// Aplica o plano do driver, o da tela e os ajustes do Windows. Desligado
    /// ou com jogo aberto, não grava nada.
    pub fn aplicar(&mut self) -> Result<Resultado, Recusa> {
        self.aplicar_com(true)
    }

    /// `sessao_usuario = false` (tarefa do logon, como SYSTEM): driver e
    /// ajustes do Windows em HKLM; a tela e o HKCU ficam para a janela.
    fn aplicar_com(&mut self, sessao_usuario: bool) -> Result<Resultado, Recusa> {
        if !self.estado.ligado {
            return Err(Recusa::Desligado);
        }
        let v = varredura::varrer(&self.base);
        if !v.abertos.is_empty() {
            return Err(Recusa::JogoAberto(v.abertos));
        }
        let api = NvApi::load().map_err(|e| Recusa::Driver(e.to_string()))?;
        let mut d = DrsReal::abrir(&api).map_err(|e| Recusa::Driver(e.to_string()))?;
        let diff = motor::planejar(&d, &self.regras, &self.base, &self.estado, &v.jogos)
            .map_err(Recusa::Driver)?;
        let mut tela_real = TelaReal::new(&api);
        let tela_pendente = sessao_usuario
            && tela_real
                .ler()
                .is_some_and(|l| !tela::planejar(&l).is_empty());
        let mut sis = SistemaReal::new(sessao_usuario);
        let (ajustes, reverter) = sistema::planejar(
            &sis,
            &diff.plano,
            &self.regras.catalogo,
            &diff.jogos,
            &self.estado,
            diff.capacidades.hags,
        )
        .map_err(Recusa::Outro)?;
        let sistema_pendente = !ajustes.is_empty() || !reverter.is_empty();
        if diff.vazio() && !tela_pendente && !sistema_pendente {
            return Ok(Resultado::default());
        }
        self.conferir_jogos(&v)?;
        let caminho = self.caminho.clone();
        let mut r = Resultado::default();
        if !diff.vazio() {
            r = motor::aplicar(
                &mut d,
                &self.regras.catalogo,
                &mut self.estado,
                &diff,
                |e| e.salvar(&caminho),
            )
            .map_err(Recusa::Outro)?;
        }
        if tela_pendente {
            let t = tela::aplicar(&mut tela_real, &mut self.estado, |e| e.salvar(&caminho))
                .map_err(Recusa::Outro)?;
            r.somar(t);
        }
        if sistema_pendente {
            let s = sistema::aplicar(&mut sis, &mut self.estado, &ajustes, &reverter, |e| {
                e.salvar(&caminho)
            })
            .map_err(Recusa::Outro)?;
            r.somar(s);
        }
        Ok(r)
    }

    /// Desfazer tudo: volta o que o app gravou e desliga.
    pub fn desfazer(&mut self) -> Result<Resultado, Recusa> {
        self.conferir_jogos(&Varredura::default())?;
        let api = NvApi::load().map_err(|e| Recusa::Driver(e.to_string()))?;
        let mut d = DrsReal::abrir(&api).map_err(|e| Recusa::Driver(e.to_string()))?;
        let caminho = self.caminho.clone();
        let mut r = motor::desfazer(&mut d, &self.regras.catalogo, &mut self.estado, |e| {
            e.salvar(&caminho)
        })
        .map_err(Recusa::Outro)?;
        let t = tela::desfazer(&mut TelaReal::new(&api), &mut self.estado, |e| {
            e.salvar(&caminho)
        })
        .map_err(Recusa::Outro)?;
        r.somar(t);
        let s = sistema::desfazer(&mut SistemaReal::new(true), &mut self.estado, |e| {
            e.salvar(&caminho)
        })
        .map_err(Recusa::Outro)?;
        r.somar(s);
        Ok(r)
    }

    /// Liga de novo e aplica.
    pub fn religar(&mut self) -> Result<Resultado, Recusa> {
        self.estado.ligado = true;
        self.persistir().map_err(Recusa::Outro)?;
        self.aplicar()
    }

    /// Guarda as preferências e aplica.
    pub fn definir_preferencias(&mut self, prefs: Preferences) -> Result<Resultado, Recusa> {
        self.estado.preferencias = prefs;
        self.persistir().map_err(Recusa::Outro)?;
        self.aplicar()
    }

    /// Última conferência antes de tocar no driver.
    fn conferir_jogos(&self, v: &Varredura) -> Result<(), Recusa> {
        match varredura::jogos_abertos(&self.base, &v.jogos) {
            Ok(a) if a.is_empty() => Ok(()),
            Ok(a) => Err(Recusa::JogoAberto(a)),
            Err(e) => Err(Recusa::JogoAberto(vec![e])),
        }
    }
}

fn preencher(p: &mut Painel, diff: &Diff) {
    let caps = &diff.capacidades;
    p.gpu = Some(format!(
        "{} · driver {}.{:02}",
        caps.arquitetura, caps.driver_version.0[0], caps.driver_version.0[1]
    ));
    p.ajustes_globais = diff.plano.global.len();
    p.pendentes_globais = diff.pendentes(&crate::nucleo::Alvo::Global);
    p.pendentes = diff.mudancas.len() + diff.reverter.len();
    p.avisos.extend(diff.ignorados.iter().cloned());
    p.jogos = diff
        .jogos
        .iter()
        .map(|j| {
            let alvo = crate::nucleo::Alvo::Jogo(j.perfil.clone());
            JogoPainel {
                nome: j.nome.clone(),
                ajustes: diff.plano.mudancas(&alvo).len(),
                pendentes: diff.pendentes(&alvo),
                orientacoes: diff
                    .plano
                    .resumos
                    .get(&j.perfil)
                    .map(|r| r.orientacoes.clone())
                    .unwrap_or_default(),
                icone: None,
            }
        })
        .collect();
    p.jogos.sort_by_key(|j| j.nome.to_lowercase());
}

/// `nv-tuner --aplicar`: aplica sem janela e registra o resultado em
/// `%ProgramData%\nv-tuner\aplicar.log`. Devolve o código de saída.
pub fn aplicar_sem_janela() -> i32 {
    let (codigo, texto) = match App::carregar() {
        Err(e) => (1, format!("regras inválidas: {e}")),
        Ok(mut app) => match app.aplicar_com(false) {
            Ok(r) if r.falhas.is_empty() => {
                (0, format!("ok: {} ajuste(s) gravado(s)", r.confirmadas))
            }
            Ok(r) => (
                1,
                format!(
                    "{} ajuste(s) gravado(s); falhas: {}",
                    r.confirmadas,
                    r.falhas.join("; ")
                ),
            ),
            // Nada a fazer agora: não é erro.
            Err(Recusa::Desligado) => (0, "desligado: nada gravado".into()),
            Err(r @ Recusa::JogoAberto(_)) => (0, format!("adiado: {r}")),
            Err(r) => (1, r.to_string()),
        },
    };
    let linha = format!("{} {texto}\n", crate::versao_e_hora());
    let pasta = motor::estado::pasta_dados();
    let _ = std::fs::create_dir_all(&pasta);
    let _ = std::fs::write(pasta.join("aplicar.log"), linha);
    eprintln!("{texto}");
    codigo
}

/// `nv-tuner --plano`: só lê e mostra o estado, o plano e os jogos.
pub fn mostrar_plano() -> i32 {
    let app = match App::carregar() {
        Ok(a) => a,
        Err(e) => {
            println!("regras inválidas: {e}");
            return 1;
        }
    };
    let p = app.painel();
    println!("nv-tuner {}", env!("CARGO_PKG_VERSION"));
    println!("ligado: {}", if p.ligado { "sim" } else { "não" });
    println!("preferências: {:?}", p.preferencias);
    if let Some(e) = &p.erro_driver {
        println!("driver: {e}");
        return 1;
    }
    println!("GPU: {}", p.gpu.as_deref().unwrap_or("?"));
    println!("ajustes globais: {}", p.ajustes_globais);
    println!("pendentes: {}", p.pendentes);
    if !p.abertos.is_empty() {
        println!("jogos abertos: {}", p.abertos.join(", "));
    }
    for j in &p.jogos {
        println!(
            "- {}: {} ajuste(s), {} pendente(s)",
            j.nome, j.ajustes, j.pendentes
        );
    }
    for t in &p.tela {
        println!("- tela: {t}");
    }
    for s in &p.sistema {
        println!("- Windows: {s}");
    }
    for a in &p.avisos {
        println!("aviso: {a}");
    }
    0
}

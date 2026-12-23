//! O app: junta estado, detecção, motor e driver. Usado pela janela e pelo
//! `nv-tuner --aplicar` (tarefa agendada, no logon e depois de instalar um
//! driver NVIDIA).
//!
//! Cada operação abre a NVAPI e uma sessão nova do driver e as fecha no fim.
//! Com jogo ou anticheat aberto, nada é gravado.
//!
//! Sem placa NVIDIA, o ambiente é só o Windows: o driver e a tela (que usa a
//! NVAPI) ficam de fora, e os originais deles que o estado tiver continuam lá,
//! para quando houver driver. Com placa NVIDIA, ou sem saber se há, o driver
//! que falha é erro e nada é gravado.
//!
//! A tela (taxa de atualização e faixa dinâmica, [`motor::tela`]) só é
//! ajustada pela janela, na sessão do usuário: a tarefa agendada roda como
//! SYSTEM, sem acesso aos modos de vídeo.
//!
//! Energia, boot e arquivo de paginação ([`motor::ambiente`]) são da máquina: a
//! janela e a tarefa agendada os aplicam, com ou sem placa NVIDIA.
//!
//! O XMP/EXPO desligado ([`crate::deteccao::xmp`]) é da BIOS: o painel só o
//! informa. Não é ajuste pendente, porque o app não o aplica.

#[cfg(test)]
mod testes;

use std::path::PathBuf;

use nvt_drs::{ProfileRef, SettingValue};

use crate::deteccao::xmp::{self, XmpDesligado};
use crate::exclusao::{self, Adiado, Nomes};
use crate::motor::ambiente::{self, AjusteAmbiente, OriginalAmbiente};
use crate::motor::sistema::{self, AjusteSistema, OriginalSistema, Sistema, SistemaReal};
use crate::motor::tela::{self, Tela};
use crate::motor::varredura::Varredura;
use crate::motor::{self, Diff, DriverStore, Estado, Maquina, MaquinaReal, Resultado};
use crate::nucleo::{BaseJogos, Catalogo, ConjuntoRegras, Orientacao, Preferences};

/// Por que uma operação não gravou nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// Jogos ou anticheats abertos (ou lista de processos indisponível).
    JogoAberto(Vec<String>),
    /// Há placa NVIDIA (ou não deu para saber) e o driver falhou: ausente, sem
    /// GPU ou erro da NVAPI.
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
    /// Quantos o driver ainda não tem, mais os valores gravados a corrigir.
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
    /// Não há placa NVIDIA: só o Windows é ajustado.
    pub sem_nvidia: bool,
    /// GPU e driver, ex.: "turing · driver 621.40".
    pub gpu: Option<String>,
    /// Ajustes do plano no perfil global.
    pub ajustes_globais: usize,
    /// Quantos o driver ainda não tem, mais os valores gravados a corrigir.
    pub pendentes_globais: usize,
    /// Ajustes que o driver ainda não tem (global + jogos + correções +
    /// reversões + tela).
    pub pendentes: usize,
    /// Ajustes do driver pendentes, já descritos (o `--plano` os lista).
    pub driver: Vec<String>,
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
    /// XMP/EXPO desligado na BIOS: só informado, com ou sem placa NVIDIA,
    /// ligado ou desligado.
    pub xmp: Option<XmpDesligado>,
}

/// O que uma aplicação vai gravar, planejado por inteiro antes da primeira
/// gravação.
struct Pendencias {
    diff: Diff,
    /// Há ajuste de tela a gravar.
    tela: bool,
    sistema: Vec<AjusteSistema>,
    sistema_reverter: Vec<OriginalSistema>,
    ambiente: Vec<AjusteAmbiente>,
    ambiente_reverter: Vec<OriginalAmbiente>,
}

impl Pendencias {
    fn tem_sistema(&self) -> bool {
        !self.sistema.is_empty() || !self.sistema_reverter.is_empty()
    }

    fn tem_ambiente(&self) -> bool {
        !self.ambiente.is_empty() || !self.ambiente_reverter.is_empty()
    }

    /// Nada a gravar.
    fn vazias(&self) -> bool {
        self.diff.vazio() && !self.tela && !self.tem_sistema() && !self.tem_ambiente()
    }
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
        self.painel_em(&MaquinaReal::default(), &SistemaReal::new(true))
    }

    fn painel_em(&self, m: &impl Maquina, sis: &impl Sistema) -> Painel {
        let v = m.varrer(&self.base);
        let mut p = Painel {
            ligado: self.estado.ligado,
            preferencias: self.estado.preferencias.clone(),
            abertos: v.abertos.clone(),
            avisos: v.avisos.clone(),
            xmp: m.smbios().as_ref().and_then(xmp::verificar),
            ..Painel::default()
        };
        p.avisos.extend(self.aviso_estado.clone());
        let diff = match driver_do_pc(m) {
            None => {
                p.sem_nvidia = true;
                Ok(self.planejar_sem_driver(m, &v))
            }
            Some(Ok(d)) => motor::planejar(&d, &self.regras, &self.base, &self.estado, &v.jogos)
                .inspect(|diff| p.driver = descrever_driver(&d, &self.regras.catalogo, diff)),
            Some(Err(e)) => Err(Recusa::Driver(e).to_string()),
        };
        match diff {
            Ok(diff) => {
                preencher(&mut p, &diff);
                match sistema::planejar(
                    sis,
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
                let (ajustes, reverter) = self.planejar_ambiente(m, sis, &diff);
                p.pendentes += ajustes.len() + reverter.len();
                p.sistema
                    .extend(ajustes.iter().map(AjusteAmbiente::descricao));
                p.sistema.extend(
                    reverter
                        .iter()
                        .map(|o| format!("{}: volta ao original", o.descricao())),
                );
                for j in &mut p.jogos {
                    j.icone = v
                        .jogos
                        .iter()
                        .find(|e| e.nome == j.nome)
                        .and_then(|e| e.icone.clone());
                }
            }
            Err(e) => p.erro_driver = Some(e),
        }
        // A tela usa a NVAPI.
        if !p.sem_nvidia {
            if let Some(l) = m.tela().and_then(|t| t.ler()) {
                p.tela = tela::planejar(&l).iter().map(|a| a.descricao()).collect();
                p.pendentes += p.tela.len();
            }
        }
        p
    }

    fn planejar_ambiente(
        &self,
        m: &impl Maquina,
        sis: &impl Sistema,
        diff: &Diff,
    ) -> (Vec<AjusteAmbiente>, Vec<OriginalAmbiente>) {
        ambiente::planejar(
            &m.energia(),
            &m.boot(),
            sis,
            m.processador().is_some_and(|c| c.x3d_de_dois_ccds()),
            &diff.plano,
            &self.regras.catalogo,
            &self.estado,
        )
    }

    fn planejar_sem_driver(&self, m: &impl Maquina, v: &Varredura) -> Diff {
        motor::planejar_sem_driver(
            m.hags_sem_nvidia(),
            &self.regras,
            &self.base,
            &self.estado,
            &v.jogos,
        )
    }

    /// Aplica o plano do driver, o da tela e os ajustes do Windows. Sem placa
    /// NVIDIA, só os do Windows. Desligado ou com jogo aberto, não grava nada.
    pub fn aplicar(&mut self) -> Result<Resultado, Recusa> {
        self.aplicar_com(true)
    }

    /// `sessao_usuario = false` (tarefa agendada, como SYSTEM): driver e
    /// ajustes do Windows em HKLM; a tela e o HKCU ficam para a janela.
    fn aplicar_com(&mut self, sessao_usuario: bool) -> Result<Resultado, Recusa> {
        self.aplicar_em(
            &MaquinaReal::default(),
            &mut SistemaReal::new(sessao_usuario),
        )
    }

    fn aplicar_em(
        &mut self,
        m: &impl Maquina,
        sis: &mut impl Sistema,
    ) -> Result<Resultado, Recusa> {
        let v = self.varrer_liberado(m)?;
        // `None` = sem placa NVIDIA.
        let mut driver = driver_do_pc(m).transpose().map_err(Recusa::Driver)?;
        let diff = self.planejar_diff(m, driver.as_ref(), &v)?;
        // A tela usa a NVAPI, e só a sessão do usuário a ajusta.
        let mut tela_real = match driver {
            Some(_) if sis.hkcu_do_usuario() => m.tela(),
            _ => None,
        };
        let pendencias = self.planejar_pendencias(m, sis, diff, tela_real.as_ref())?;
        if pendencias.vazias() {
            return Ok(Resultado::default());
        }
        self.conferir_jogos(m, &v)?;
        self.gravar_pendencias(m, sis, driver.as_mut(), tela_real.as_mut(), &pendencias)
    }

    /// A varredura, se o app está ligado e não há jogo aberto.
    fn varrer_liberado(&self, m: &impl Maquina) -> Result<Varredura, Recusa> {
        if !self.estado.ligado {
            return Err(Recusa::Desligado);
        }
        let v = m.varrer(&self.base);
        if !v.abertos.is_empty() {
            return Err(Recusa::JogoAberto(v.abertos));
        }
        Ok(v)
    }

    /// O plano contra o driver; sem ele, só o do Windows.
    fn planejar_diff<S: DriverStore>(
        &self,
        m: &impl Maquina,
        driver: Option<&S>,
        v: &Varredura,
    ) -> Result<Diff, Recusa> {
        match driver {
            Some(d) => motor::planejar(d, &self.regras, &self.base, &self.estado, &v.jogos)
                .map_err(Recusa::Driver),
            None => Ok(self.planejar_sem_driver(m, v)),
        }
    }

    /// Junta ao plano do driver o que falta na tela e no Windows. Só lê.
    fn planejar_pendencias<T: Tela>(
        &self,
        m: &impl Maquina,
        sis: &impl Sistema,
        diff: Diff,
        tela_real: Option<&T>,
    ) -> Result<Pendencias, Recusa> {
        let tela_pendente = tela_real
            .and_then(|t| t.ler())
            .is_some_and(|l| !tela::planejar(&l).is_empty());
        let (ajustes, reverter) = sistema::planejar(
            sis,
            &diff.plano,
            &self.regras.catalogo,
            &diff.jogos,
            &self.estado,
            diff.capacidades.hags,
        )
        .map_err(Recusa::Outro)?;
        let (ambiente, ambiente_reverter) = self.planejar_ambiente(m, sis, &diff);
        Ok(Pendencias {
            diff,
            tela: tela_pendente,
            sistema: ajustes,
            sistema_reverter: reverter,
            ambiente,
            ambiente_reverter,
        })
    }

    /// Grava o que está pendente: driver, tela, registro e ambiente, nesta
    /// ordem.
    fn gravar_pendencias<D: DriverStore, T: Tela>(
        &mut self,
        m: &impl Maquina,
        sis: &mut impl Sistema,
        driver: Option<&mut D>,
        tela_real: Option<&mut T>,
        p: &Pendencias,
    ) -> Result<Resultado, Recusa> {
        let caminho = self.caminho.clone();
        let mut r = Resultado::default();
        if let Some(d) = driver.filter(|_| !p.diff.vazio()) {
            r = motor::aplicar(d, &self.regras.catalogo, &mut self.estado, &p.diff, |e| {
                e.salvar(&caminho)
            })
            .map_err(Recusa::Outro)?;
        }
        if let Some(t) = tela_real.filter(|_| p.tela) {
            let t = tela::aplicar(t, &mut self.estado, |e| e.salvar(&caminho))
                .map_err(Recusa::Outro)?;
            r.somar(t);
        }
        if p.tem_sistema() {
            let s = sistema::aplicar(
                sis,
                &mut self.estado,
                &p.sistema,
                &p.sistema_reverter,
                |e| e.salvar(&caminho),
            )
            .map_err(Recusa::Outro)?;
            r.somar(s);
        }
        if p.tem_ambiente() {
            let a = ambiente::aplicar(
                &mut m.energia(),
                &mut m.boot(),
                sis,
                &mut self.estado,
                &p.ambiente,
                &p.ambiente_reverter,
                |e| e.salvar(&caminho),
            )
            .map_err(Recusa::Outro)?;
            r.somar(a);
        }
        Ok(r)
    }

    /// Desfazer tudo: volta o que o app gravou e desliga. Sem placa NVIDIA,
    /// volta o Windows e guarda os originais do driver e da tela.
    pub fn desfazer(&mut self) -> Result<Resultado, Recusa> {
        self.desfazer_em(&MaquinaReal::default(), &mut SistemaReal::new(true))
    }

    fn desfazer_em(
        &mut self,
        m: &impl Maquina,
        sis: &mut impl Sistema,
    ) -> Result<Resultado, Recusa> {
        self.conferir_jogos(m, &Varredura::default())?;
        let driver = driver_do_pc(m).transpose().map_err(Recusa::Driver)?;
        let caminho = self.caminho.clone();
        let mut r = Resultado::default();
        match driver {
            Some(mut d) => {
                r = motor::desfazer(&mut d, &self.regras.catalogo, &mut self.estado, |e| {
                    e.salvar(&caminho)
                })
                .map_err(Recusa::Outro)?;
                if let Some(mut t) = m.tela() {
                    let t = tela::desfazer(&mut t, &mut self.estado, |e| e.salvar(&caminho))
                        .map_err(Recusa::Outro)?;
                    r.somar(t);
                }
            }
            // Sem onde voltar o driver e a tela: só desliga.
            None => {
                self.estado.ligado = false;
                self.persistir().map_err(Recusa::Outro)?;
            }
        }
        let s = sistema::desfazer(sis, &mut self.estado, |e| e.salvar(&caminho))
            .map_err(Recusa::Outro)?;
        r.somar(s);
        let a = ambiente::desfazer(
            &mut m.energia(),
            &mut m.boot(),
            sis,
            &mut self.estado,
            |e| e.salvar(&caminho),
        )
        .map_err(Recusa::Outro)?;
        r.somar(a);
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

    /// Última conferência antes de gravar.
    fn conferir_jogos(&self, m: &impl Maquina, v: &Varredura) -> Result<(), Recusa> {
        match m.jogos_abertos(&self.base, &v.jogos) {
            Ok(a) if a.is_empty() => Ok(()),
            Ok(a) => Err(Recusa::JogoAberto(a)),
            Err(e) => Err(Recusa::JogoAberto(vec![e])),
        }
    }
}

/// O driver deste PC. `None` = não há placa NVIDIA. Com ela, ou sem saber, a
/// sessão ou o erro dela.
///
/// A placa só é procurada quando o driver não abre ou não lista GPU: um driver
/// que funciona nunca é deixado de lado.
fn driver_do_pc<M: Maquina>(m: &M) -> Option<Result<M::Driver<'_>, String>> {
    let driver = m.driver();
    let funciona = driver
        .as_ref()
        .is_ok_and(|d| d.gpus().is_ok_and(|g| !g.is_empty()));
    if !funciona && m.placa_nvidia() == Ok(false) {
        return None;
    }
    Some(driver)
}

/// Uma linha por pendência do driver que `diff` conta (mudanças, correções e
/// reversões): onde, setting, valor atual e valor desejado. Só lê.
fn descrever_driver<S: DriverStore>(driver: &S, catalogo: &Catalogo, diff: &Diff) -> Vec<String> {
    // Pelo nome do valor no catálogo, quando ele tem um.
    let valor = |id: u32, v: &SettingValue| match v {
        SettingValue::Dword(n) => catalogo
            .por_id(id)
            .and_then(|d| d.nome_do_valor(*n))
            .map_or_else(|| n.to_string(), str::to_owned),
        outro => format!("{outro:?}"),
    };
    let atual = |id: u32, v: Option<&SettingValue>| {
        v.map_or_else(|| "não definido".to_owned(), |v| valor(id, v))
    };
    const REMOVER: &str = "remover (volta ao padrão)";
    let linha = |perfil: &ProfileRef, setting: &str, atual: String, desejado: String| {
        let onde = match perfil {
            ProfileRef::Base => "global",
            ProfileRef::Named(n) => diff
                .jogos
                .iter()
                .find(|j| j.perfil.eq_ignore_ascii_case(n))
                .map_or(n.as_str(), |j| &j.nome),
        };
        format!("{onde}: {setting}: {atual} → {desejado}")
    };

    let mudancas = diff.mudancas.iter().map(|m| {
        let id = m.mudanca.id;
        let anterior = m.mudanca.valor_anterior.map(SettingValue::Dword);
        linha(
            &m.perfil,
            &m.mudanca.setting,
            atual(id, anterior.as_ref()),
            valor(id, &SettingValue::Dword(m.mudanca.valor)),
        )
    });
    let correcoes = diff.correcoes.iter().map(|c| {
        linha(
            &c.perfil,
            &c.setting,
            valor(c.id, &c.atual),
            c.para.map_or_else(
                || REMOVER.to_owned(),
                |v| valor(c.id, &SettingValue::Dword(v)),
            ),
        )
    });
    let reversoes = diff.reverter.iter().map(|o| {
        // O `diff` não traz o valor de agora do que volta ao original.
        let lido = driver.ler_setting(&o.perfil, o.id).ok().flatten();
        let nome = catalogo
            .por_id(o.id)
            .map_or_else(|| format!("0x{:08X}", o.id), |d| d.nome.clone());
        linha(
            &o.perfil,
            &nome,
            atual(o.id, lido.as_ref().map(|s| &s.value)),
            o.valor
                .as_ref()
                .map_or_else(|| REMOVER.to_owned(), |v| valor(o.id, v)),
        )
    });
    mudancas.chain(correcoes).chain(reversoes).collect()
}

fn preencher(p: &mut Painel, diff: &Diff) {
    let caps = &diff.capacidades;
    p.gpu = (!p.sem_nvidia).then(|| {
        format!(
            "{} · driver {}.{:02}",
            caps.arquitetura, caps.driver_version.0[0], caps.driver_version.0[1]
        )
    });
    p.ajustes_globais = diff.plano.global.len();
    p.pendentes_globais = diff.pendentes(&crate::nucleo::Alvo::Global);
    p.pendentes = diff.mudancas.len() + diff.correcoes.len() + diff.reverter.len();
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
/// `%ProgramData%\nv-tuner\aplicar.log`. Devolve o código de saída. Com a
/// janela aberta, em qualquer sessão, não lê nem grava o estado ([`exclusao`]).
pub fn aplicar_sem_janela() -> i32 {
    let (codigo, texto) = aplicar_na_vez(&exclusao::NOMES, carregar_e_aplicar);
    let linha = format!("{} {texto}\n", crate::versao_e_hora());
    let pasta = motor::estado::pasta_dados();
    let _ = std::fs::create_dir_all(&pasta);
    let _ = std::fs::write(pasta.join("aplicar.log"), linha);
    eprintln!("{texto}");
    codigo
}

/// Roda `aplicar`, que carrega e grava o estado, só se for a vez do
/// `--aplicar`; devolve o código de saída e o texto do registro.
fn aplicar_na_vez(nomes: &Nomes, aplicar: impl FnOnce() -> (i32, String)) -> (i32, String) {
    match exclusao::na_vez_do_aplicar(nomes, aplicar) {
        Ok(r) => r,
        Err(Adiado::JanelaAberta) => (0, "adiado: janela do FrameTune aberta".into()),
        Err(Adiado::Mutex(e)) => (1, format!("adiado: mutex indisponível (erro {e})")),
    }
}

fn carregar_e_aplicar() -> (i32, String) {
    match App::carregar() {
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
    }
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
    // Antes do driver: vale mesmo que ele falhe.
    if let Some(x) = &p.xmp {
        println!("- BIOS: {}", x.aviso());
    }
    if let Some(e) = &p.erro_driver {
        println!("driver: {e}");
        return 1;
    }
    if p.sem_nvidia {
        println!("sem placa NVIDIA: o driver não é ajustado");
    } else {
        println!("GPU: {}", p.gpu.as_deref().unwrap_or("?"));
        println!("ajustes globais: {}", p.ajustes_globais);
    }
    println!("pendentes: {}", p.pendentes);
    for d in &p.driver {
        println!("- driver: {d}");
    }
    if !p.abertos.is_empty() {
        println!("jogos abertos: {}", p.abertos.join(", "));
    }
    for j in &p.jogos {
        if p.sem_nvidia {
            println!("- {}", j.nome);
        } else {
            println!(
                "- {}: {} ajuste(s), {} pendente(s)",
                j.nome, j.ajustes, j.pendentes
            );
        }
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

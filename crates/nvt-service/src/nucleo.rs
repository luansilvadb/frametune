//! Lógica do serviço, independente do SCM, das threads e do driver real.
//!
//! [`Nucleo`] guarda o motor, os jogos detectados e o estado próprio do
//! serviço (autonomia, última aplicação, alertas) e expõe:
//!
//! - [`Nucleo::iniciar`] / [`Nucleo::ciclo`]: deriva → tratamento → plano →
//!   aplicação, respeitando autonomia e modo somente leitura;
//! - [`Nucleo::notificar_mudanca_drs`] / [`Nucleo::tick`]: debounce das
//!   notificações do diretório do DRS, verificação e varredura periódicas,
//!   ignorando as mudanças que o próprio serviço gravou;
//! - [`Nucleo::tratar`]: tratador das requisições do IPC.
//!
//! Toda gravação no DRS passa pelo portão do motor
//! ([`Engine::pode_gravar`], T-02). Com jogo ou anticheat vigiado em
//! execução, a ação fica pendente ([`AcaoPendente`]) e é reavaliada a cada
//! [`Config::intervalo_adiamento`]; ao fechar o jogo, roda uma vez (F1-07).
//! A pendência só sai depois que a ação dá certo: um erro que não é
//! adiamento é tentado de novo no mesmo intervalo, até
//! [`TENTATIVAS_PENDENTE`] vezes, e então vira aviso e é descartada. A
//! restauração pendente nunca é descartada: depois das tentativas rápidas
//! segue no intervalo de verificação (P03). Ela fica também em `servico.json`
//! e é retomada quando o serviço reinicia.
//!
//! Muitos ajustes de volta ao padrão sem troca de versão do driver (P23)
//! pausam a autonomia sem gravar nem travar nada; só o "Aplicar agora"
//! explícito reaplica, salvo se a leitura seguinte mostrar que nada mudou ou
//! se a versão nova do driver aparecer em até [`PRAZO_DRIVER_NOVO`].
//!
//! `servico.json` tem uma cópia, gravada antes dele e refeita ao iniciar. Com
//! ele ilegível, ou ausente depois de o formato novo o ter criado, e sem a
//! cópia, nada é gravado no driver até a pessoa religar
//! ([`MotivoPausa::EstadoPerdido`]). Um estado da v0.5.0 sem `servico.json` não
//! é perda: ela só o criava ao aplicar, pausar ou adiar o Desfazer.
//!
//! Jogo instalado que a detecção ainda não identificou (aberto quando o serviço
//! iniciou, por exemplo) tem os exes da pasta vigiados pelo portão, que abre e
//! fecha com eles; a varredura é refeita quando nenhum está aberto, com espera
//! crescente a partir de [`ESPERA_CONFIRMACAO`]. Só quando a pasta não pôde ser
//! listada o portão fica retido: até a listagem ou, se ela falhar
//! [`TENTATIVAS_CONFIRMACAO`] vezes, com o que já se conhece. Sem a lista de
//! processos, nenhuma tentativa é gasta e nada é liberado (P24).
//!
//! O tempo é sempre passado por quem chama (`agora`), para os testes
//! controlarem o relógio.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nvt_core::{
    Alvo, AvisoPlano, BaseJogos, DefSetting, ImpactoVisual as ImpactoRegra, Origem, Preferences,
};
use nvt_drs::ProfileRef;
use nvt_engine::{
    AcaoReversao, Adiamento, Aplicacao, Armazem, ClasseDeriva, CodigoAviso, Deriva, Diff,
    Divergencia, DriverStore, Engine, ErroEngine, Esperado, JogoEntrada, MAX_TRAVADAS, MotivoReset,
    OrigemRegistro, Portao, Resultado, Vigilancia, casar_na_base, mesmo_alvo, mesmo_nome_perfil,
};
use nvt_ipc::{
    AcaoHistorico, Aviso, Capacidades, CodigoErro, EntradaHistorico, FalhaRestauracao, MotivoPausa,
    Mudanca, NivelAviso, Plano, PlanoPerfil, Requisicao, Resposta, StatusMudanca,
};
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, warn};

use crate::nomes;

mod adiamento;
mod ciclo;
mod estado;
mod ipc;
mod mapa;
mod requisicoes;
mod rota;
#[cfg(test)]
mod testes_confirmacao;

use estado::*;
pub use ipc::*;
pub(crate) use mapa::*;
pub(crate) use rota::*;

/// Abre uma sessão nova do DRS (o driver só é relido ao abrir a sessão).
pub type Fabrica<'a, S> = Box<dyn FnMut() -> Resultado<S> + 'a>;
/// Varre os jogos instalados.
pub type Varredor<'a> = Box<dyn FnMut() -> Vec<JogoEntrada> + 'a>;
/// O que vigiar além dos jogos da última varredura.
pub type LeitorVigilancia<'a> = Box<dyn FnMut() -> Vigilancia + 'a>;
/// Assinatura do diretório do DRS (nome, tamanho, data de modificação).
pub type Assinatura = Vec<(String, u64, u128)>;
/// Calcula a [`Assinatura`] atual (`None` se indisponível).
pub type Assinador<'a> = Box<dyn FnMut() -> Option<Assinatura> + 'a>;

/// Nome do perfil global no protocolo IPC.
pub const PERFIL_GLOBAL: &str = "global";
const ARQ_SERVICO: &str = "servico.json";
/// Cópia de [`ARQ_SERVICO`], gravada antes dele.
const ARQ_SERVICO_COPIA: &str = "servico.anterior.json";
/// Até quanto depois da pausa por reset externo uma versão nova do driver
/// ainda explica o reset.
pub const PRAZO_DRIVER_NOVO: Duration = Duration::from_secs(24 * 60 * 60);
const ALERTAS_MAX: usize = 100;
/// Execuções seguidas com erro (que não é adiamento) antes de a ação
/// pendente ser descartada; a restauração, em vez disso, passa ao intervalo
/// de verificação.
pub const TENTATIVAS_PENDENTE: u32 = 3;
/// Espera até a primeira varredura de confirmação com jogo não identificado;
/// dobra a cada uma.
pub const ESPERA_CONFIRMACAO: Duration = Duration::from_secs(5);
/// Varreduras de confirmação antes de soltar o portão sem a pasta listada por
/// inteiro (5 + 10 + 20 + 40 + 80 = 155 s).
pub const TENTATIVAS_CONFIRMACAO: u32 = 5;

/// Intervalos do laço.
#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Impede qualquer gravação (driver e estado).
    pub somente_leitura: bool,
    /// Verificação periódica de deriva.
    pub intervalo_verificacao: Duration,
    /// Nova varredura de jogos.
    pub intervalo_varredura: Duration,
    /// Silêncio exigido após a última notificação do DRS antes de verificar.
    pub debounce: Duration,
    /// Notificações até este tempo depois de uma gravação própria são ignoradas.
    pub janela_propria: Duration,
    /// Reavaliação do portão enquanto houver ação pendente (jogo aberto).
    pub intervalo_adiamento: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            somente_leitura: false,
            intervalo_verificacao: Duration::from_secs(10 * 60),
            intervalo_varredura: Duration::from_secs(6 * 60 * 60),
            debounce: Duration::from_secs(3),
            janela_propria: Duration::from_secs(15),
            intervalo_adiamento: Duration::from_secs(15),
        }
    }
}

/// Gravação que ficou para quando o jogo fechar (F1-07). Só uma por vez: a
/// mais recente substitui as anteriores, exceto [`AcaoPendente::RestaurarOriginal`],
/// que vence qualquer outra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoPendente {
    /// Aplicação do plano (automática, preferências, destravar, “Aplicar agora”).
    AplicarPlano,
    /// Tratamento de deriva com reaplicação no driver.
    TratarDeriva,
    /// “Restaurar original”.
    RestaurarOriginal,
}

impl AcaoPendente {
    fn ipc(self) -> nvt_ipc::AcaoAdiada {
        match self {
            Self::AplicarPlano => nvt_ipc::AcaoAdiada::AplicarPlano,
            Self::TratarDeriva => nvt_ipc::AcaoAdiada::TratarDeriva,
            Self::RestaurarOriginal => nvt_ipc::AcaoAdiada::RestaurarOriginal,
        }
    }
}

/// Ação pendente e o último adiamento visto pelo portão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pendente {
    pub acao: AcaoPendente,
    pub adiamento: Adiamento,
    /// Execuções que já falharam (erro que não é adiamento).
    pub tentativas: u32,
    /// Erro da última execução que falhou (limpo quando o portão adia de
    /// novo): enquanto houver, a pendência não é exibida como jogo aberto.
    pub ultimo_erro: Option<String>,
}

impl Pendente {
    /// O portão de fato adiou (processos vigiados ou lista indisponível) e a
    /// última execução não falhou por outro erro? A pendência carregada do
    /// disco, ainda não reavaliada (processos vazios), não é adiamento real.
    fn adiamento_real(&self) -> bool {
        self.ultimo_erro.is_none()
            && (self.adiamento.lista_indisponivel || !self.adiamento.processos.is_empty())
    }
}

/// Como agir diante da deriva encontrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tratamento {
    /// Só lê e alerta.
    SoVer,
    /// Sozinho (ciclo, preferência, reescaneamento): reset sem troca de versão
    /// do driver pausa a autonomia em vez de regravar.
    Autonomo,
    /// "Aplicar agora": reaplica também o reset externo.
    Explicito,
}

/// Última aplicação de plano (persistida em `servico.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimaAplicacao {
    pub quando_unix: u64,
    pub mudancas: u32,
    pub falhas: u32,
}

/// Estado próprio do serviço (`<estado-dir>\servico.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoServico {
    /// Pausada por `RestaurarOriginal`, por um reset externo ou pela perda
    /// deste registro (ver [`EstadoServico::motivo_da_pausa`]). Reativada por
    /// `AplicarAgora`; a do reset externo, também sozinha (leitura transitória
    /// ou versão nova do driver em até [`PRAZO_DRIVER_NOVO`]).
    pub autonomia_pausada: bool,
    pub pausada_em_unix: Option<u64>,
    pub ultima_aplicacao: Option<UltimaAplicacao>,
    /// `RestaurarOriginal` adiada pelo portão (desde quando, Unix): retomada
    /// quando o serviço reinicia. Ausente nos arquivos antigos.
    #[serde(default)]
    pub restauracao_pendente_desde_unix: Option<u64>,
    #[serde(default)]
    pub geracao_restauracao: u64,
    /// Por que está pausada. Ausente nos arquivos antigos, em que só havia a
    /// pausa do "Desfazer tudo".
    #[serde(default)]
    pub motivo_pausa: Option<MotivoPausa>,
    /// Última tentativa da restauração pendente que falhou.
    #[serde(default)]
    pub restauracao_falha: Option<FalhaRestauracao>,
    /// "Aplicar agora" explícito que ainda não conseguiu gravar (jogo aberto,
    /// erro): reaplicar um reset externo continua autorizado até dar certo.
    #[serde(default)]
    pub reaplicacao_autorizada: bool,
    /// Pausa por reset externo: versão do driver vista antes dele.
    #[serde(default)]
    pub reset_driver: Option<u32>,
    /// Pausa por reset externo: falta a leitura seguinte, que diz se foi
    /// transitória.
    #[serde(default)]
    pub reset_reler: bool,
}

/// De onde veio o [`EstadoServico`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LeituraServico {
    /// `servico.json`.
    EmDia,
    /// Ainda não criado: instalação nova ou estado da v0.5.0.
    Nova,
    /// `servico.json` ausente ou ilegível (motivo): veio da cópia.
    Copia(String),
    /// Existia e nem a cópia serve (motivo): não se sabe se estava pausado.
    Perdido(String),
}

impl EstadoServico {
    /// Por que a autonomia está pausada (`None` = ativa).
    pub fn motivo_da_pausa(&self) -> Option<MotivoPausa> {
        self.autonomia_pausada
            .then(|| self.motivo_pausa.unwrap_or(MotivoPausa::Desfazer))
    }

    /// Restauração pendente no formato do protocolo.
    pub(crate) fn restauracao_ipc(&self) -> Option<nvt_ipc::RestauracaoPendente> {
        self.restauracao_pendente_desde_unix
            .map(|desde_unix| nvt_ipc::RestauracaoPendente {
                desde_unix,
                falha: self.restauracao_falha.clone(),
            })
    }

    /// Pausa por reset externo (P23): nada a restaurar, a geração não muda.
    /// `driver` = versão vista antes do reset.
    pub(crate) fn pausar_por_reset(
        &mut self,
        driver: u32,
        dir: Option<&Path>,
    ) -> std::io::Result<()> {
        let mut novo = self.clone();
        novo.autonomia_pausada = true;
        novo.pausada_em_unix = Some(agora_unix());
        novo.motivo_pausa = Some(MotivoPausa::ResetExterno);
        novo.reset_driver = Some(driver);
        novo.reset_reler = true;
        self.persistir(novo, dir)
    }

    /// A versão `driver` explica o reset que pausou: apareceu dentro do prazo e
    /// o relógio não recuou.
    fn reset_era_driver_novo(&self, driver: u32, agora: u64) -> bool {
        self.motivo_da_pausa() == Some(MotivoPausa::ResetExterno)
            && self.reset_driver.is_some_and(|antes| antes != driver)
            && self
                .pausada_em_unix
                .and_then(|pausa| agora.checked_sub(pausa))
                .is_some_and(|decorrido| decorrido <= PRAZO_DRIVER_NOVO.as_secs())
    }

    /// A pausa por reset externo não vale mais: volta a ligar sozinho.
    fn encerrar_reset(&mut self, dir: Option<&Path>) -> std::io::Result<()> {
        let mut novo = self.clone();
        novo.ligar();
        self.persistir(novo, dir)
    }

    fn ligar(&mut self) {
        self.autonomia_pausada = false;
        self.pausada_em_unix = None;
        self.motivo_pausa = None;
        self.reset_driver = None;
        self.reset_reler = false;
    }

    /// Não se sabe se estava pausado, com restauração pendente ou ligado:
    /// pausado até a pessoa religar.
    fn perdido() -> Self {
        Self {
            autonomia_pausada: true,
            pausada_em_unix: Some(agora_unix()),
            motivo_pausa: Some(MotivoPausa::EstadoPerdido),
            ..Self::default()
        }
    }

    /// Aviso da pausa por estado perdido, enquanto durar.
    pub(crate) fn aviso_perdido(&self) -> Option<Aviso> {
        (self.motivo_da_pausa() == Some(MotivoPausa::EstadoPerdido))
            .then(|| Aviso::estado_servico_perdido(self.pausada_em_unix.unwrap_or_default()))
    }

    pub(crate) fn pedir_restauracao(&mut self, dir: Option<&Path>) -> std::io::Result<()> {
        let desfazendo = self.motivo_da_pausa() == Some(MotivoPausa::Desfazer);
        if self.restauracao_pendente_desde_unix.is_some() && desfazendo {
            return Ok(());
        }
        let mut novo = self.clone();
        if !desfazendo || novo.geracao_restauracao == 0 {
            novo.geracao_restauracao = novo
                .geracao_restauracao
                .checked_add(1)
                .ok_or_else(|| std::io::Error::other("limite de gerações de restauração"))?;
        }
        let agora = agora_unix();
        novo.autonomia_pausada = true;
        novo.pausada_em_unix = Some(agora);
        novo.motivo_pausa = Some(MotivoPausa::Desfazer);
        novo.restauracao_pendente_desde_unix = Some(agora);
        novo.restauracao_falha = None;
        novo.reaplicacao_autorizada = false;
        novo.reset_driver = None;
        novo.reset_reler = false;
        self.persistir(novo, dir)
    }

    pub(crate) fn retomar_autonomia(&mut self, dir: Option<&Path>) -> std::io::Result<()> {
        // Por erro, com as tentativas rápidas esgotadas: religar cancela a
        // restauração (os originais continuam na proveniência).
        let cancelar = self.restauracao_falha.as_ref().is_some_and(|f| f.esgotada);
        if !self.autonomia_pausada && !cancelar {
            return Ok(());
        }
        let mut novo = self.clone();
        novo.reaplicacao_autorizada |= matches!(
            self.motivo_da_pausa(),
            Some(MotivoPausa::ResetExterno | MotivoPausa::EstadoPerdido)
        );
        novo.ligar();
        if cancelar {
            novo.restauracao_pendente_desde_unix = None;
            novo.restauracao_falha = None;
        }
        self.persistir(novo, dir)
    }

    fn persistir(&mut self, novo: Self, dir: Option<&Path>) -> std::io::Result<()> {
        if let Some(dir) = dir {
            novo.salvar(dir)?;
        }
        *self = novo;
        Ok(())
    }

    /// Carrega de `dir`, sem gravar nada (ver [`LeituraServico`]).
    pub fn carregar(dir: Option<&Path>) -> Self {
        dir.map_or_else(Self::default, |d| Self::ler(d).0)
    }

    /// Carrega de `dir` e diz de onde veio: `servico.json`, a cópia, o padrão
    /// (ainda não criado) ou, se já existiu e não há cópia, pausado por estado
    /// perdido.
    pub(crate) fn ler(dir: &Path) -> (Self, LeituraServico) {
        let motivo = match ler_servico(&dir.join(ARQ_SERVICO)) {
            Ok(Some(e)) => return (e, LeituraServico::EmDia),
            Ok(None) => None,
            Err(motivo) => Some(motivo),
        };
        let copia = ler_servico(&dir.join(ARQ_SERVICO_COPIA));
        let detalhe = || motivo.clone().unwrap_or_else(|| "ausente".into());
        match copia {
            Ok(Some(e)) => (e, LeituraServico::Copia(detalhe())),
            Ok(None) if motivo.is_none() && !nvt_engine::gravado_no_formato_novo(dir) => {
                (Self::default(), LeituraServico::Nova)
            }
            _ => (Self::perdido(), LeituraServico::Perdido(detalhe())),
        }
    }

    /// Grava em `dir`, primeiro a cópia: nunca mais atrasada que `servico.json`.
    pub fn salvar(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let texto = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        gravar_copia(dir, &texto);
        gravar_arquivo(dir, ARQ_SERVICO, &texto)
    }

    /// Refaz a cópia, se não for igual: uma versão que não a mantém (v0.5.0)
    /// grava só `servico.json`.
    fn sincronizar_copia(&self, dir: &Path) {
        let copia = ler_servico(&dir.join(ARQ_SERVICO_COPIA));
        if !matches!(copia, Ok(Some(c)) if c == *self)
            && let Ok(texto) = serde_json::to_string_pretty(self)
        {
            gravar_copia(dir, &texto);
        }
    }

    /// `dir` acabou de substituir um diretório posto em `quarentena`: se o
    /// registro do serviço ficou lá (não confiável), está perdido.
    pub(crate) fn perder_na_quarentena(quarentena: &Path, dir: &Path) -> std::io::Result<()> {
        let existia = [ARQ_SERVICO, ARQ_SERVICO_COPIA]
            .iter()
            .any(|a| fs::symlink_metadata(quarentena.join(a)).is_ok());
        if existia || nvt_engine::gravado_no_formato_novo(quarentena) {
            Self::perdido().salvar(dir)?;
        }
        Ok(())
    }
}

fn gravar_copia(dir: &Path, texto: &str) {
    if let Err(e) = gravar_arquivo(dir, ARQ_SERVICO_COPIA, texto) {
        warn!("falha ao gravar {ARQ_SERVICO_COPIA}: {e}");
        // Uma cópia atrasada valeria como atual.
        let _ = fs::remove_file(dir.join(ARQ_SERVICO_COPIA));
    }
}

/// `Ok(None)` = não existe; `Err` = existe e não serve (motivo).
fn ler_servico(caminho: &Path) -> Result<Option<EstadoServico>, String> {
    let aberto = crate::diretorio::abrir_sem_reparse(caminho, fs::OpenOptions::new().read(true));
    let mut f = match aberto {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut s = String::new();
    std::io::Read::read_to_string(&mut f, &mut s).map_err(|e| e.to_string())?;
    serde_json::from_str(&s)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Grava `nome` em `dir` (temporário novo + renomear). O temporário é sempre
/// criado do zero (`create_new`, sem seguir reparse points): um link plantado
/// no lugar dele é removido (o próprio link, não o alvo).
fn gravar_arquivo(dir: &Path, nome: &str, texto: &str) -> std::io::Result<()> {
    let tmp = dir.join(format!("{nome}.tmp"));
    let _ = fs::remove_file(&tmp);
    let mut f = crate::diretorio::abrir_sem_reparse(
        &tmp,
        fs::OpenOptions::new().write(true).create_new(true),
    )?;
    std::io::Write::write_all(&mut f, texto.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, dir.join(nome))
}

/// Segundos Unix agora.
pub fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// ISO 8601 UTC (`AAAA-MM-DDTHH:MM:SSZ`, formato do `nvt-engine`) para Unix.
pub fn iso_para_unix(s: &str) -> u64 {
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d), Some(hh), Some(mm), Some(ss)) =
        (n(0, 4), n(5, 7), n(8, 10), n(11, 13), n(14, 16), n(17, 19))
    else {
        return 0;
    };
    // days_from_civil (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let dias = era * 146_097 + doe - 719_468;
    u64::try_from(dias * 86_400 + hh * 3600 + mm * 60 + ss).unwrap_or(0)
}

/// Lógica do serviço sobre um [`DriverStore`].
pub struct Nucleo<'a, S: DriverStore> {
    engine: Engine<S>,
    regras_drs: nvt_core::ConjuntoRegras,
    aceites_drs: BTreeSet<String>,
    /// F3-13: jogos com limite de FPS efetivo no próprio jogo (SID da sessão
    /// de console) → regra. O perfil DRS deles recebe `limite_fps = off`.
    limites_jogo: BTreeMap<nvt_core::IdJogo, String>,
    fabrica: Fabrica<'a, S>,
    varredor: Varredor<'a>,
    leitor_vigilancia: LeitorVigilancia<'a>,
    assinador: Assinador<'a>,
    cfg: Config,
    dir: Option<PathBuf>,
    servico: EstadoServico,
    jogos: Vec<JogoEntrada>,
    /// Quando `jogos` veio de uma varredura.
    varrido_unix: Option<u64>,
    /// A da última varredura (P24).
    vigilancia: Vigilancia,
    /// Comando de console: varre uma vez só, sem confirmação a esperar.
    uma_varredura: bool,
    /// Varreduras de confirmação feitas para os jogos não identificados.
    confirmacoes: u32,
    /// Próxima varredura de confirmação (`None` = nenhuma ou a marcar).
    proxima_confirmacao: Option<Instant>,
    /// Quando o driver foi lido pela última vez (só para exibir).
    lido_unix: u64,
    /// Última falha de cada (perfil, setting) ao gravar, até dar certo (só para
    /// exibir, só em memória).
    falhas: BTreeMap<(String, u32), nvt_ipc::FalhaMapa>,
    alertas: Vec<nvt_ipc::AlertaDeriva>,
    /// Avisos da abertura do estado (acumulados: o arquivo corrompido só é
    /// visto na primeira abertura, depois de renomeado).
    avisos_estado: Vec<Aviso>,
    /// Erros isolados por perfil da última aplicação.
    erros_aplicacao: Vec<Aviso>,
    /// Erros isolados por perfil do último tratamento de deriva.
    erros_deriva: Vec<Aviso>,
    /// Ação pendente descartada após [`TENTATIVAS_PENDENTE`] falhas.
    erros_pendente: Vec<Aviso>,
    /// Jogos ignorados no último plano calculado e quando.
    ignorados: Vec<nvt_ipc::JogoIgnorado>,
    ignorados_unix: u64,
    /// Avisos do último plano calculado (G-SYNC sem VRR etc.) e quando mudaram.
    avisos_plano: Vec<AvisoPlano>,
    avisos_plano_unix: u64,
    ultima_gravacao: Option<Instant>,
    assinatura_propria: Option<Assinatura>,
    mudanca_pendente: Option<Instant>,
    proxima_verificacao: Instant,
    proxima_varredura: Instant,
    /// Portão de gravação, o mesmo em cada motor recriado por `renovar`.
    portao: Portao,
    /// Gravação adiada por jogo aberto (F1-07).
    pendente: Option<Pendente>,
    /// Próxima consulta ao portão (só com `pendente`).
    proxima_reavaliacao: Option<Instant>,
}

#[cfg(test)]
mod testes {
    use super::iso_para_unix;

    #[test]
    fn iso_ida_e_volta() {
        assert_eq!(iso_para_unix("1970-01-01T00:00:00Z"), 0);
        assert_eq!(iso_para_unix("2025-11-25T13:45:00Z"), 1_764_078_300);
        assert_eq!(iso_para_unix("lixo"), 0);
    }
}

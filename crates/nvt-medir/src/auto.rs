//! `nvt-medir auto`: mede candidatos sem ninguém, com um simulador (`--sim`):
//! o `nvt-sim` em Direct3D 11, Direct3D 12 e Vulkan (padrão) ou o `nvt-bevy`
//! em Direct3D 12 e Vulkan (`sim.rs`).
//!
//! **Estratos.** Cada (cenário, API) é um estrato, com uma base e os
//! candidatos que valem nele.
//!
//! **Sessões curtas.** Cada sessão roda o simulador com aquecimento interno
//! e [`UTEIS_PADRAO`] s medidos, com as quatro fases em ciclos de
//! [`CICLO_PADRAO`] s. O PresentMon fica ligado a passada inteira e as
//! sessões são recortadas pelo QPC do simulador, sem margens. No fim de cada
//! passada, a sessão que não passa pela trava de validade (`quadros.rs`) vira
//! `.recusada.*`, com o motivo em `recusadas.txt`; a execução continua.
//!
//! **Passadas.** A passada `p` roda um bloco de cada estrato; a ordem dentro
//! do bloco é sorteada (semente no `meta.json`) e invertida na passada
//! seguinte, o que cancela deriva lenta do PC (clocks, temperatura).
//! - Passadas 1–2: base e todos os candidatos.
//! - Corte (PRD §6.1): sai o candidato que em 2 contra 2, em nenhuma métrica
//!   do veredito, ainda consegue chegar em 4 contra 4 nem a melhora
//!   (p ≤ 1/70) nem a piora (p ≤ 1/20), nem tem todas as sessões na mesma
//!   direção (ainda pode disparar a rodada limítrofe). Rejulgamentos,
//!   controles (`--controle`), compostos e `--sem-corte` nunca saem.
//! - Passadas 3–4: os que sobraram, e sempre a base do cenário `livre` (ela
//!   serve para a regressão).
//! - Passadas 5–8: confirmação, com sessões novas de base e candidato, para
//!   quem melhorou (com `--controle`, para todos).
//! - Rodada limítrofe (PRD §6.6), agendada sozinha: quem na descoberta teve
//!   tendência de 1–2 % (todas as sessões na mesma direção, sem piora de
//!   estabilidade nem de latência) roda [`SESSOES_LIMITROFE`] passadas com
//!   sessões novas de base e candidato em `<cenário>/<api>/limitrofe/`; quem
//!   melhora ≥ 1 % com p ≤ 1/70 confirma em outras [`SESSOES_LIMITROFE`] em
//!   `limitrofe-confirmacao/`. Sem corte. Controles e compostos não entram;
//!   `--sem-limitrofe` desliga (o estrato fica limítrofe, nunca aplicado).
//!
//! **Base** (PRD §4, `ambiente.rs`). As regras do repositório (da árvore, ou
//! de `--base-de <rev>`), aplicadas pelo kit com o motor do `nv_tuner`; o
//! FrameTune instalado fica desligado e fechado. Antes de cada sessão, com o
//! candidato desligado, o FrameTune é conferido e a base é replanejada (tem de
//! estar exatamente como as regras pedem); na troca de API as regras são
//! aplicadas de novo. No fim, sempre (também em erro ou Ctrl+C), candidato →
//! regras → preparo voltam e o DRS é comparado com o de antes.
//!
//! **Compostos** (M15). `ciclo-final` (`livre`) e `ciclo-final-jogo`
//! (`jogo`), só com `--base-de <rev>`: ligar = aplicar as regras da árvore,
//! voltar = aplicar de novo as da base. Sem corte, nunca promovidos; a
//! execução serve ao `decidir --validacao`.
//!
//! **Instável** (M16). Candidato cuja sessão derruba o simulador (código ≠ 0)
//! ou o trava (mais de [`FATOR_TRAVADO`]× a duração prevista; o processo é
//! encerrado) sai da execução e fica em `instaveis.txt`; base que falha
//! aborta.
//!
//! **Lotes da varredura** (fase E, `varredura.rs`). `auto lote-3 …` (ou `checar
//! lote-3 …`) vale pelos candidatos do lote; eles ficam fora do padrão.
//!
//! **Padrão.** Sem nomes, o `auto` mede os candidatos novos, os rejulgamentos
//! das regras atuais e a regressão. Os já decididos nesta cena ficam de fora
//! (`decisoes.json` do `nvt-sim`, `decisoes-bevy.json` do Bevy e
//! `decisoes-conjuntas.json` do `decidir`); `--tudo` traz de volta os
//! arquivados e os decididos.
//!
//! Cada execução fica em `local/medicao/execucoes/<AAAAMMDD-HHMMSS>/`, com
//! `<cenário>/<api>/` (CSV, quadros e resumo de cada sessão), `meta.json`,
//! `relatorio.txt` e `promocao.toml` (proposta: o `auto` nunca grava em
//! `regras/`; quem aplica é o `nvt-medir decidir … --aplicar`).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::ambiente::{Base, interrupcao};
use crate::candidatos::{self, Candidato, Cenario};
use crate::estatistica::{ALFA_CONFIRMA, ALFA_DANO, ALFA_DESCOBERTA, ainda_pode};
use crate::quadros::{self, Trava};
use crate::relatorio::{
    self, CONFIRMACAO, CORTADOS, Decisao, Efeito, GANHO_MINIMO_LIMITROFE_PCT, Grupo, LIMITROFE,
    LIMITROFE_CONFIRMACAO, METRICAS, SESSOES_LIMITROFE, SemPiora, Sessao,
};
use crate::sim::Simulador;
use crate::{PASTA, opcao, presentmon, varredura};

/// Versão da cena do `nvt-sim`: execuções com cenas diferentes não se
/// comparam.
pub const CENA: &str = "nvt-sim 3 (ciclo 6 s, 12 s úteis, QPC)";
/// Segundos medidos por sessão.
pub const UTEIS_PADRAO: u32 = 12;
/// Ciclo das quatro fases, em segundos.
pub const CICLO_PADRAO: u32 = 6;
/// Aquecimento dentro de cada sessão, fora da medição, em segundos.
pub const AQUECER_SESSAO: u32 = 2;
/// Aquecimento térmico no começo da execução, em segundos.
const AQUECER_EXECUCAO: u32 = 45;
/// Sessões por lado na descoberta e na confirmação.
pub(crate) const BLOCOS: u32 = 4;
/// Passada do corte (depois dela, 2 contra 2).
const CORTE: u32 = 2;
/// Classe de prioridade alta do Windows (`HIGH_PRIORITY_CLASS`).
const PRIORIDADE_ALTA: u32 = 0x80;
/// Classe de prioridade acima do normal (`ABOVE_NORMAL_PRIORITY_CLASS`).
const PRIORIDADE_ACIMA_NORMAL: u32 = 0x8000;
/// Uma sessão que passa deste múltiplo da duração prevista travou: o
/// processo é encerrado e o candidato sai como instável.
const FATOR_TRAVADO: f64 = 3.0;
/// Decisões conjuntas do `decidir`, em `local/medicao/`.
pub const DECISOES_CONJUNTAS: &str = "decisoes-conjuntas.json";

pub(crate) fn execucoes() -> PathBuf {
    Path::new(PASTA).join("execucoes")
}

/// `AAAAMMDD-HHMMSS` em UTC, sem dependências.
pub(crate) fn carimbo() -> String {
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let [a, m, d, h, min, s] = data_utc(agora);
    format!("{a:04}{m:02}{d:02}-{h:02}{min:02}{s:02}")
}

/// Ano, mês, dia, hora, minuto e segundo em UTC, de segundos desde 1970.
pub(crate) fn data_utc(s: u64) -> [u64; 6] {
    let (dias, resto) = (s / 86_400, s % 86_400);
    // Conversão de dias desde 1970 para data civil (Howard Hinnant).
    let z = dias + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = yoe + era * 400 + u64::from(m <= 2);
    [a, m, d, resto / 3600, (resto / 60) % 60, resto % 60]
}

/// Gerador pseudoaleatório pequeno (xorshift64*), sem dependências.
pub(crate) struct Sorteio(u64);

impl Sorteio {
    pub(crate) fn novo(semente: u64) -> Self {
        Self(semente.max(1))
    }
    fn proximo(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn embaralhar<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.proximo() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

/// PresentMon ligado durante uma passada: um CSV por processo, em QPC.
struct Captura {
    filho: Child,
    pasta: PathBuf,
}

const SESSAO_ETW: &str = "nvt-medir";

impl Captura {
    fn iniciar(pasta: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
        let mut cmd = Command::new(presentmon()?);
        cmd.args(["--session_name", SESSAO_ETW, "--stop_existing_session"]);
        // Os executáveis dos dois simuladores, nos dois cenários.
        for exe in crate::sim::EXES {
            cmd.args(["--process_name", exe]);
        }
        let filho = cmd
            .args([
                "--multi_csv",
                "--qpc_time",
                "--no_track_input",
                "--no_console_stats",
                "--set_circular_buffer_size",
                "16384",
                "--output_file",
            ])
            .arg(pasta.join("passada.csv"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("PresentMon: {e}"))?;
        // Tempo para a sessão ETW começar.
        std::thread::sleep(Duration::from_millis(1500));
        Ok(Self {
            filho,
            pasta: pasta.to_owned(),
        })
    }

    /// Encerra a captura e devolve os CSVs por pid.
    fn encerrar(mut self) -> Result<BTreeMap<u32, PathBuf>, String> {
        let _ = Command::new(presentmon()?)
            .args(["--session_name", SESSAO_ETW, "--terminate_existing_session"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.filho.wait();
        let mut por_pid = BTreeMap::new();
        for e in std::fs::read_dir(&self.pasta)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let p = e.path();
            let Some(nome) = p.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Some(pid) = nome.rsplit('-').next().and_then(|x| x.parse().ok()) {
                por_pid.insert(pid, p);
            }
        }
        Ok(por_pid)
    }
}

/// Opções de `auto`, `checar` e `calibrar`.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    pub sim: Simulador,
    pub uteis: u32,
    pub ciclo: u32,
    pub apis: Vec<String>,
    pub semente: u64,
    /// `--latencia` (só Bevy); `None` = a da cena fixada.
    pub latencia: Option<u32>,
    /// `--pipeline` (só Bevy): pipelined rendering ligado.
    pub pipeline: bool,
    /// `--controle` (PRD §6.3): sem corte e confirmação sempre.
    pub controle: bool,
    /// `--sem-corte`.
    pub sem_corte: bool,
    /// `--sem-limitrofe`: não agenda a rodada limítrofe (PRD §6.6); o estrato
    /// com tendência de 1–2 % fica limítrofe (nunca aplicado).
    pub sem_limitrofe: bool,
    /// `--base-de <rev>`: a base são as regras dessa revisão (validação
    /// cumulativa, M15); `None` = as da árvore.
    pub base_de: Option<String>,
}

impl Opcoes {
    /// Latência máxima de quadros que o Bevy recebe.
    pub fn latencia(&self) -> u32 {
        self.latencia.unwrap_or(crate::sim::LATENCIA_BEVY)
    }

    /// Pipelined rendering que o Bevy recebe.
    pub fn pipeline(&self) -> bool {
        self.pipeline || crate::sim::PIPELINE_BEVY
    }

    /// Cena desta execução (a fixada do simulador, ou marcada com a latência
    /// e o pipeline quando diferem).
    pub fn cena(&self) -> String {
        self.sim.cena_com(self.latencia(), self.pipeline())
    }

    fn args_sim(&self) -> Vec<String> {
        self.sim.args_extra(self.latencia(), self.pipeline())
    }

    /// Grupos mascarados numa API.
    fn fora(&self, api: &str) -> Vec<Grupo> {
        self.sim.fora(api)
    }
}

/// Um estrato: cenário, API e os candidatos que valem nele.
#[derive(Debug, Clone, PartialEq)]
pub struct Estrato {
    pub cenario: Cenario,
    pub api: String,
    pub candidatos: Vec<&'static str>,
}

impl Estrato {
    fn pasta(&self, execucao: &Path) -> PathBuf {
        execucao.join(self.cenario.nome()).join(&self.api)
    }
    fn rotulo(&self) -> String {
        format!("{}/{}", self.cenario.nome(), self.api)
    }
}

/// Estratos da execução: os de cada candidato, mais o cenário `livre` em
/// todas as APIs (regressão).
pub fn estratos(lista: &[&'static str], apis: &[String]) -> Vec<Estrato> {
    let mut v = Vec::new();
    for c in Cenario::TODOS {
        for a in c.apis() {
            if !apis.iter().any(|x| x == a) {
                continue;
            }
            let cands: Vec<&'static str> = lista
                .iter()
                .copied()
                .filter(|n| {
                    candidatos::candidato(n).is_some_and(|x| x.cenario == c)
                        && candidatos::vale_para(n, a)
                })
                .collect();
            if c == Cenario::Livre || !cands.is_empty() {
                v.push(Estrato {
                    cenario: c,
                    api: (*a).to_owned(),
                    candidatos: cands,
                });
            }
        }
    }
    v
}

/// Ordem das sessões de um estrato numa passada: sorteada nas passadas
/// ímpares e invertida nas pares (se os rótulos não mudaram). `memoria`
/// guarda a última ordem de cada estrato.
pub(crate) fn ordem(
    chave: &str,
    rotulos: &[&'static str],
    memoria: &mut BTreeMap<String, Vec<&'static str>>,
    sorteio: &mut Sorteio,
    passada: u32,
) -> Vec<&'static str> {
    if passada % 2 == 0 {
        if let Some(anterior) = memoria.get(chave) {
            let mut a = anterior.clone();
            let mut b = rotulos.to_vec();
            a.sort_unstable();
            b.sort_unstable();
            if a == b {
                let mut o = anterior.clone();
                o.reverse();
                return o;
            }
        }
    }
    let mut o = rotulos.to_vec();
    sorteio.embaralhar(&mut o);
    memoria.insert(chave.to_owned(), o.clone());
    o
}

/// Sessões previstas e tempo estimado de uma execução, em minutos: pior caso
/// (ninguém cortado, todos confirmados) e caso típico (um terço chega às
/// passadas 3–4 e nenhum à confirmação).
pub fn estimativa(e: &[Estrato], o: &Opcoes) -> (u32, f64, f64) {
    let n: u32 = e.iter().map(|x| 1 + x.candidatos.len() as u32).sum();
    let cands: u32 = e.iter().map(|x| x.candidatos.len() as u32).sum();
    let livres = e.iter().filter(|x| x.cenario == Cenario::Livre).count() as u32;
    let pior = BLOCOS * n * 2;
    let tipico = CORTE * n + (BLOCOS - CORTE) * (livres + cands.div_ceil(3) * 2);
    (pior, minutos(e, o, pior), minutos(e, o, tipico))
}

/// Minutos de `sessoes` sessões, com o aquecimento da execução.
fn minutos(e: &[Estrato], o: &Opcoes, sessoes: u32) -> f64 {
    let por_sessao = f64::from(o.uteis + AQUECER_SESSAO) + o.sim.custo_sessao();
    let apis: BTreeSet<&str> = e.iter().map(|x| x.api.as_str()).collect();
    let aquecer = f64::from(AQUECER_EXECUCAO) + 12.0 * apis.len() as f64;
    (f64::from(sessoes) * por_sessao + aquecer) / 60.0
}

/// O candidato pode ter rodada limítrofe (PRD §6.6)? Nunca os compostos nem
/// numa execução `--controle` (só procuram piora), nem com `--sem-limitrofe`.
/// Rejulgamentos entram.
pub fn elegivel_limitrofe(nome: &str, controle: bool, sem_limitrofe: bool) -> bool {
    !controle && !sem_limitrofe && !candidatos::eh_composto(nome)
}

/// Passadas de um candidato no pior caso: descoberta e confirmação
/// (4 + 4); o elegível à rodada limítrofe, descoberta, rodada e confirmação
/// dela (4 + 8 + 8). A confirmação 4×4 e a rodada se excluem.
pub fn passadas_pior(nome: &str, o: &Opcoes) -> u32 {
    if elegivel_limitrofe(nome, o.controle, o.sem_limitrofe) {
        BLOCOS + 2 * SESSOES_LIMITROFE
    } else {
        2 * BLOCOS
    }
}

/// Pior caso com a rodada limítrofe: (candidatos elegíveis, sessões,
/// minutos). A base faz as 8 passadas de hoje e mais 16 nos estratos com
/// candidato elegível; cada candidato, [`passadas_pior`].
pub fn estimativa_limitrofe(e: &[Estrato], o: &Opcoes) -> (u32, u32, f64) {
    let (mut elegiveis, mut sessoes) = (0, 0);
    for x in e {
        let k = x
            .candidatos
            .iter()
            .filter(|c| elegivel_limitrofe(c, o.controle, o.sem_limitrofe))
            .count() as u32;
        elegiveis += k;
        sessoes += 2 * BLOCOS + if k > 0 { 2 * SESSOES_LIMITROFE } else { 0 };
        sessoes += x
            .candidatos
            .iter()
            .map(|c| passadas_pior(c, o))
            .sum::<u32>();
    }
    (elegiveis, sessoes, minutos(e, o, sessoes))
}

/// Texto do `auto --plano` (função pura): simulador, base, estratos e as
/// estimativas típica, pior e "pior com rodada limítrofe" (PRD §6.6).
pub fn texto_plano(o: &Opcoes, estratos: &[Estrato]) -> String {
    use std::fmt::Write;
    let mut t = String::new();
    let _ = writeln!(
        t,
        "simulador {} · cena “{}” · APIs {}",
        o.sim.nome(),
        o.cena(),
        o.apis.join(", ")
    );
    let _ = writeln!(
        t,
        "base: regras {} aplicadas pelo kit (FrameTune instalado desligado e fechado)",
        o.base_de
            .as_deref()
            .map_or_else(|| "da árvore de trabalho".to_owned(), |r| format!("de {r}"))
    );
    if o.controle {
        let _ = writeln!(t, "controle: sem corte, confirmação sempre");
    }
    for e in estratos {
        let _ = writeln!(t, "{:<14} base + {}", e.rotulo(), e.candidatos.join(", "));
    }
    let (sessoes_max, min_max, min_tipico) = estimativa(estratos, o);
    let _ = writeln!(
        t,
        "até {sessoes_max} sessões de {} s · típico ~{min_tipico:.0} min, pior caso ~{min_max:.0} min",
        o.uteis
    );
    let n = SESSOES_LIMITROFE;
    let (k, sessoes, min) = estimativa_limitrofe(estratos, o);
    if o.controle {
        let _ = writeln!(
            t,
            "pior com rodada limítrofe: igual ao pior caso (--controle não tem rodada limítrofe)"
        );
    } else if o.sem_limitrofe {
        let _ = writeln!(
            t,
            "pior com rodada limítrofe: igual ao pior caso (desligada por --sem-limitrofe)"
        );
    } else if k == 0 {
        let _ = writeln!(
            t,
            "pior com rodada limítrofe: igual ao pior caso (nenhum candidato elegível)"
        );
    } else {
        let _ = writeln!(
            t,
            "pior com rodada limítrofe: até {sessoes} sessões, ~{min:.0} min ({k} candidatos elegíveis em {BLOCOS} + {n} + {n} = {} passadas, contra {} no pior caso)",
            BLOCOS + 2 * n,
            2 * BLOCOS
        );
    }
    t
}

/// Falha de uma sessão.
#[derive(Debug, Clone, PartialEq)]
enum Falha {
    /// O simulador saiu com erro ou travou: o candidato sai da execução.
    Instavel(String),
    /// Erro do kit, do ambiente ou da base: aborta.
    Erro(String),
}

impl Falha {
    fn texto(self) -> String {
        match self {
            Falha::Instavel(m) | Falha::Erro(m) => m,
        }
    }
}

impl From<String> for Falha {
    fn from(e: String) -> Self {
        Falha::Erro(e)
    }
}

/// Lê um pipe inteiro numa thread (o simulador pode escrever muito no
/// stderr; ler só no fim travaria o processo com o pipe cheio).
fn coletar<R: Read + Send + 'static>(p: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(mut p) = p {
            let _ = p.read_to_end(&mut v);
        }
        v
    })
}

/// Roda o simulador e devolve o stdout (o resumo). Código ≠ 0 ou mais que
/// `limite` (processo encerrado) = [`Falha::Instavel`].
fn rodar_simulador(exe: &Path, args: &[OsString], limite: Duration) -> Result<String, Falha> {
    let nome = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut filho = Command::new(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Falha::Erro(format!("{}: {e}", exe.display())))?;
    let saida = coletar(filho.stdout.take());
    let erros = coletar(filho.stderr.take());
    let inicio = Instant::now();
    let status = loop {
        match filho.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if interrupcao::pedida() => {
                let _ = filho.kill();
                let _ = filho.wait();
                break None;
            }
            Ok(None) if inicio.elapsed() >= limite => {
                let _ = filho.kill();
                let _ = filho.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = filho.kill();
                return Err(Falha::Erro(format!("{nome}: {e}")));
            }
        }
    };
    let saida = saida.join().unwrap_or_default();
    let erros = erros.join().unwrap_or_default();
    // O Ctrl+C chega também ao simulador: a sessão não conta e o candidato
    // não vira instável.
    interrupcao::conferir().map_err(Falha::Erro)?;
    match status {
        None => Err(Falha::Instavel(format!(
            "{nome} passou de {} s ({FATOR_TRAVADO}× o previsto) e foi encerrado",
            limite.as_secs()
        ))),
        Some(st) if !st.success() => {
            let erros = String::from_utf8_lossy(&erros);
            let ultima = erros.lines().rev().find(|l| !l.trim().is_empty());
            Err(Falha::Instavel(format!(
                "{nome} saiu com {st}{}",
                ultima
                    .map(|l| format!(": {}", l.trim()))
                    .unwrap_or_default()
            )))
        }
        Some(_) => Ok(String::from_utf8_lossy(&saida).trim().to_owned()),
    }
}

/// Uma sessão que rodou e espera o CSV do fim da passada.
struct Feita {
    pid: u32,
    arquivo: PathBuf,
    /// Hz do monitor no fim da sessão (trava 5).
    hz_fim: Option<u32>,
}

/// Uma execução em andamento: simulador compilado, pasta, opções, base e o
/// estado das passadas.
struct Rodada<'a> {
    sim: &'a Path,
    pasta: &'a Path,
    o: &'a Opcoes,
    base: &'a mut Base,
    sorteio: Sorteio,
    memoria: BTreeMap<String, Vec<&'static str>>,
    /// Candidatos que derrubaram ou travaram o simulador.
    instaveis: BTreeSet<&'static str>,
    /// Hz do monitor no começo (`meta.json`).
    hz_meta: Option<u32>,
}

impl<'a> Rodada<'a> {
    fn nova(sim: &'a Path, pasta: &'a Path, o: &'a Opcoes, base: &'a mut Base) -> Self {
        let hz_meta = base.hz_inicio();
        Self {
            sim,
            pasta,
            o,
            base,
            sorteio: Sorteio::novo(o.semente),
            memoria: BTreeMap::new(),
            instaveis: BTreeSet::new(),
            hz_meta,
        }
    }

    /// Uma sessão do simulador. Grava `<sessão>.json` e o simulador grava
    /// `<sessão>.quadros`; o CSV do PresentMon chega no fim da passada.
    /// Devolve o pid. A base já foi conferida ([`Base::antes_da_sessao`],
    /// com o candidato desligado).
    fn sessao(
        &mut self,
        c: Cenario,
        api: &str,
        arquivo: &Path,
        uteis: u32,
        aquecer: u32,
    ) -> Result<u32, Falha> {
        let exe = self.sim.with_file_name(self.o.sim.exe(c));
        let mut args: Vec<OsString> = [
            "--api",
            api,
            "--segundos",
            &uteis.to_string(),
            "--ciclo",
            &self.o.ciclo.to_string(),
            "--aquecer",
            &aquecer.to_string(),
            "--quadros",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        args.push(arquivo.with_extension("quadros").into_os_string());
        args.extend(c.args_sim().iter().map(OsString::from));
        args.extend(self.o.args_sim().into_iter().map(OsString::from));
        let previsto = f64::from(aquecer + uteis) + self.o.sim.custo_sessao();
        let limite = Duration::from_secs_f64((previsto * FATOR_TRAVADO).max(30.0));
        let resumo = rodar_simulador(&exe, &args, limite)?;
        std::fs::write(arquivo.with_extension("json"), &resumo)
            .map_err(|e| format!("{}: {e}", arquivo.display()))?;
        let v: Value =
            serde_json::from_str(&resumo).map_err(|e| format!("resumo do simulador: {e}"))?;
        if v.get("primeiro_plano")
            .and_then(Value::as_f64)
            .is_some_and(|p| p < quadros::PRIMEIRO_PLANO_MINIMO)
        {
            eprintln!("  aviso: o simulador perdeu o primeiro plano nesta sessão");
        }
        v.get("pid")
            .and_then(Value::as_u64)
            .map(|p| p as u32)
            .ok_or_else(|| Falha::Erro("resumo do simulador sem pid".into()))
    }

    /// Confere a base (candidato desligado), liga o candidato (se não for a
    /// base), roda a sessão e volta, mesmo com erro na sessão. Base que falha
    /// aborta. O composto liga e volta pelo ambiente.
    fn sessao_rotulo(
        &mut self,
        e: &Estrato,
        rotulo: &'static str,
        pasta: &Path,
    ) -> Result<Feita, Falha> {
        let arquivo = relatorio::proxima_sessao(pasta, rotulo);
        let (uteis, sim) = (self.o.uteis, self.o.sim);
        self.base.antes_da_sessao(&e.api)?;
        if rotulo == "base" {
            let pid = self
                .sessao(e.cenario, &e.api, &arquivo, uteis, AQUECER_SESSAO)
                .map_err(|f| Falha::Erro(format!("base: {}", f.texto())))?;
            let hz_fim = self.base.hz_agora();
            return Ok(Feita {
                pid,
                arquivo,
                hz_fim,
            });
        }
        let composto = candidatos::fonte_composto(rotulo);
        match composto {
            Some(f) => self.base.ligar_composto(f, &e.api)?,
            None => candidatos::ligar(Path::new(PASTA), rotulo, false, sim)?,
        }
        let r = self.sessao(e.cenario, &e.api, &arquivo, uteis, AQUECER_SESSAO);
        let hz_fim = self.base.hz_agora();
        match composto {
            Some(_) => self.base.voltar_composto(&e.api)?,
            None => {
                candidatos::voltar_candidato(Path::new(PASTA))?;
            }
        }
        match r {
            Ok(pid) => Ok(Feita {
                pid,
                arquivo,
                hz_fim,
            }),
            Err(f) => {
                // Sobras da sessão que não terminou.
                let _ = std::fs::remove_file(arquivo.with_extension("quadros"));
                let _ = std::fs::remove_file(arquivo.with_extension("json"));
                Err(f)
            }
        }
    }

    fn marcar_instavel(
        &mut self,
        e: &Estrato,
        c: &'static str,
        motivo: &str,
    ) -> Result<(), String> {
        use std::io::Write;
        println!("  {c}: instável ({motivo}): sai da execução");
        self.instaveis.insert(c);
        let linha = motivo.replace(['\n', '\r', '\t'], " ");
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.pasta.join(relatorio::INSTAVEIS))
            .and_then(|mut f| writeln!(f, "{}/{c}\t{linha}", e.rotulo()))
            .map_err(|x| format!("{}: {x}", relatorio::INSTAVEIS))
    }

    /// Uma passada: um bloco de cada estrato, com o PresentMon ligado.
    /// `vivos` diz quem roda; `subpasta` = `confirmacao` nas passadas de
    /// confirmação. No fim, cada sessão recebe o CSV e passa pela trava.
    fn passada(
        &mut self,
        n: u32,
        total: u32,
        estratos: &[Estrato],
        vivos: &BTreeMap<String, Vec<&'static str>>,
        subpasta: Option<&str>,
    ) -> Result<(), String> {
        let captura = Captura::iniciar(&self.pasta.join("pm").join(format!("passada-{n}")))?;
        let mut feitas: Vec<Feita> = Vec::new();
        let mut erro = None;
        'estratos: for e in estratos {
            let Some(cands) = vivos.get(&e.rotulo()) else {
                continue;
            };
            let mut pasta = e.pasta(self.pasta);
            if let Some(s) = subpasta {
                pasta = pasta.join(s);
            }
            if let Err(x) = std::fs::create_dir_all(&pasta) {
                erro = Some(format!("{}: {x}", pasta.display()));
                break;
            }
            let rotulos: Vec<&'static str> = std::iter::once("base")
                .chain(
                    cands
                        .iter()
                        .copied()
                        .filter(|c| !self.instaveis.contains(c)),
                )
                .collect();
            let chave = format!("{}/{}", e.rotulo(), subpasta.unwrap_or(""));
            let ordem = ordem(&chave, &rotulos, &mut self.memoria, &mut self.sorteio, n);
            let fase = subpasta.map(|s| format!(" ({s})")).unwrap_or_default();
            for r in ordem {
                if self.instaveis.contains(r) {
                    continue;
                }
                println!("passada {n}/{total} · {}{fase}: {r}", e.rotulo());
                match self.sessao_rotulo(e, r, &pasta) {
                    Ok(f) => feitas.push(f),
                    Err(Falha::Instavel(m)) => {
                        if let Err(x) = self.marcar_instavel(e, r, &m) {
                            erro = Some(x);
                            break 'estratos;
                        }
                    }
                    Err(Falha::Erro(m)) => {
                        erro = Some(m);
                        break 'estratos;
                    }
                }
            }
        }
        let por_pid = captura.encerrar()?;
        for f in &feitas {
            let nome = f
                .arquivo
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let motivo = match por_pid.get(&f.pid) {
                Some(csv) => {
                    std::fs::rename(csv, &f.arquivo)
                        .or_else(|_| std::fs::copy(csv, &f.arquivo).map(|_| ()))
                        .map_err(|e| format!("{}: {e}", f.arquivo.display()))?;
                    let trava = Trava {
                        hz_meta: self.hz_meta,
                        hz_fim: f.hz_fim,
                    };
                    match Sessao::de_arquivo_com(&f.arquivo, &trava) {
                        Ok(s) => {
                            println!("  {}", s.linha());
                            continue;
                        }
                        Err(m) => m,
                    }
                }
                None => format!("o PresentMon não gravou a sessão (pid {})", f.pid),
            };
            println!("  RECUSADA {nome}: {motivo}");
            relatorio::recusar(&f.arquivo, &motivo)?;
        }
        match erro {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Aquecimento: térmico uma vez e uma sessão curta por API (shaders e
    /// pipelines), descartados.
    fn aquecer(&mut self, estratos: &[Estrato]) -> Result<(), String> {
        let mut apis_vistas = BTreeSet::new();
        for e in estratos {
            if !apis_vistas.insert(e.api.clone()) {
                continue;
            }
            let aquecer = if apis_vistas.len() == 1 {
                AQUECER_EXECUCAO
            } else {
                10
            };
            println!("aquecimento {} ({aquecer} s)", e.api);
            let tmp = self.pasta.join(format!("aquecimento-{}.csv", e.api));
            self.base.antes_da_sessao(&e.api)?;
            self.sessao(Cenario::Livre, &e.api, &tmp, 1, aquecer)
                .map_err(|f| format!("aquecimento: {}", f.texto()))?;
            let _ = std::fs::remove_file(tmp.with_extension("json"));
            let _ = std::fs::remove_file(tmp.with_extension("quadros"));
        }
        Ok(())
    }

    fn tirar_instaveis(&self, vivos: &mut BTreeMap<String, Vec<&'static str>>) {
        for l in vivos.values_mut() {
            l.retain(|c| !self.instaveis.contains(c));
        }
    }

    /// Corte depois da passada [`CORTE`] (PRD §6.1).
    fn cortar(
        &self,
        estratos: &[Estrato],
        vivos: &mut BTreeMap<String, Vec<&'static str>>,
    ) -> Result<(), String> {
        let mut cortados = String::new();
        for e in estratos {
            let grupos = relatorio::sessoes(&e.pasta(self.pasta))?;
            let base = grupos.get("base").cloned().unwrap_or_default();
            let fora = self.o.fora(&e.api);
            let Some(lista) = vivos.get_mut(&e.rotulo()) else {
                continue;
            };
            lista.retain(|c| {
                if isento_do_corte(c, self.o.controle, self.o.sem_corte) {
                    return true;
                }
                let cand = grupos.get(*c).cloned().unwrap_or_default();
                let fica = fica_no_corte(&base, &cand, &fora);
                if !fica {
                    cortados.push_str(&format!("{}/{c}\n", e.rotulo()));
                    println!(
                        "corte · {}: {c} (sem chance de melhora, de piora nem de rodada limítrofe)",
                        e.rotulo()
                    );
                }
                fica
            });
        }
        let _ = std::fs::write(self.pasta.join(CORTADOS), cortados);
        // Estrato sem candidato vivo: só o `livre` continua (regressão).
        vivos.retain(|r, c| !c.is_empty() || r.starts_with("livre/"));
        Ok(())
    }

    /// Aquecimento, passadas, corte, confirmação e rodada limítrofe.
    fn medir(&mut self, estratos: &[Estrato]) -> Result<(), String> {
        self.aquecer(estratos)?;
        let mut total = BLOCOS * 2;
        let mut vivos: BTreeMap<String, Vec<&'static str>> = estratos
            .iter()
            .map(|e| (e.rotulo(), e.candidatos.clone()))
            .collect();
        for n in 1..=BLOCOS {
            self.passada(n, total, estratos, &vivos, None)?;
            self.tirar_instaveis(&mut vivos);
            if n == CORTE {
                self.cortar(estratos, &mut vivos)?;
            }
        }

        // Agenda da descoberta: confirmação de quem melhorou (com
        // `--controle`, todos) e rodada limítrofe de quem teve tendência de
        // 1–2 %, as duas com sessões novas.
        let ag = agenda(
            &self.descoberta(estratos, &vivos)?,
            self.o.controle,
            self.o.sem_limitrofe,
        );
        if !ag.limitrofe.is_empty() {
            total += 2 * SESSOES_LIMITROFE;
        }
        let mut conf = ag.confirmacao;
        if conf.is_empty() {
            println!("nenhuma melhora na descoberta: sem confirmação.");
        } else {
            for n in 1..=BLOCOS {
                self.passada(BLOCOS + n, total, estratos, &conf, Some(CONFIRMACAO))?;
                self.tirar_instaveis(&mut conf);
                conf.retain(|_, c| !c.is_empty());
                if conf.is_empty() {
                    break;
                }
            }
        }
        self.rodada_limitrofe(estratos, ag.limitrofe, 2 * BLOCOS, total)
    }

    /// Efeito de cada candidato vivo na descoberta, por estrato
    /// (`Limitrofe` quando a tendência de 1–2 % dispara a rodada extra).
    fn descoberta(
        &self,
        estratos: &[Estrato],
        vivos: &BTreeMap<String, Vec<&'static str>>,
    ) -> Result<Descoberta, String> {
        let mut m = Descoberta::new();
        for e in estratos {
            let grupos = relatorio::sessoes(&e.pasta(self.pasta))?;
            let Some(base) = grupos.get("base") else {
                continue;
            };
            let fora = self.o.fora(&e.api);
            for c in vivos.get(&e.rotulo()).into_iter().flatten() {
                let Some(cand) = grupos.get(*c) else {
                    continue;
                };
                m.entry(e.rotulo())
                    .or_default()
                    .push((*c, relatorio::efeito_descoberta(base, cand, &fora)));
            }
        }
        Ok(m)
    }

    /// Rodada limítrofe (PRD §6.6), depois da passada `depois`:
    /// [`SESSOES_LIMITROFE`] passadas com sessões novas de base e dos
    /// candidatos de `rodada` em `limitrofe/`, sem corte; quem melhora ≥ 1 %
    /// com p ≤ 1/70 confirma em outras [`SESSOES_LIMITROFE`] em
    /// `limitrofe-confirmacao/`.
    fn rodada_limitrofe(
        &mut self,
        estratos: &[Estrato],
        mut rodada: BTreeMap<String, Vec<&'static str>>,
        depois: u32,
        total: u32,
    ) -> Result<(), String> {
        if rodada.is_empty() {
            return Ok(());
        }
        let n = SESSOES_LIMITROFE;
        let lista: Vec<String> = rodada
            .iter()
            .map(|(e, c)| format!("{e}: {}", c.join(", ")))
            .collect();
        println!(
            "rodada limítrofe ({n}×{n}, sessões novas): {}",
            lista.join(" · ")
        );
        for k in 1..=n {
            self.passada(depois + k, total, estratos, &rodada, Some(LIMITROFE))?;
            self.tirar_instaveis(&mut rodada);
            rodada.retain(|_, c| !c.is_empty());
            if rodada.is_empty() {
                return Ok(());
            }
        }
        let mut conf: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
        for e in estratos {
            let Some(cands) = rodada.get(&e.rotulo()) else {
                continue;
            };
            let grupos = relatorio::sessoes(&e.pasta(self.pasta).join(LIMITROFE))?;
            let Some(base) = grupos.get("base") else {
                continue;
            };
            let fora = self.o.fora(&e.api);
            for &c in cands {
                let melhorou = grupos.get(c).is_some_and(|cand| {
                    matches!(
                        relatorio::efeito_com(
                            base,
                            cand,
                            ALFA_DESCOBERTA,
                            GANHO_MINIMO_LIMITROFE_PCT,
                            &fora
                        ),
                        Efeito::Melhora(_)
                    )
                });
                if melhorou {
                    conf.entry(e.rotulo()).or_default().push(c);
                }
            }
        }
        if conf.is_empty() {
            println!("rodada limítrofe sem melhora ≥ 1 %: sem confirmação dela.");
            return Ok(());
        }
        for k in 1..=n {
            self.passada(
                depois + n + k,
                total,
                estratos,
                &conf,
                Some(LIMITROFE_CONFIRMACAO),
            )?;
            self.tirar_instaveis(&mut conf);
            conf.retain(|_, c| !c.is_empty());
            if conf.is_empty() {
                break;
            }
        }
        Ok(())
    }
}

/// Efeito de cada candidato na descoberta, por estrato (`cenário/api`).
pub type Descoberta = BTreeMap<String, Vec<(&'static str, Efeito)>>;

/// Agenda depois da descoberta, por estrato: a confirmação 4×4 (melhora; com
/// `--controle`, todos) e a rodada limítrofe 8×8 (`Limitrofe`, só dos
/// elegíveis: [`elegivel_limitrofe`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Agenda {
    pub confirmacao: BTreeMap<String, Vec<&'static str>>,
    pub limitrofe: BTreeMap<String, Vec<&'static str>>,
}

/// Agenda a partir dos efeitos da descoberta por estrato
/// ([`relatorio::efeito_descoberta`]); função pura.
pub fn agenda(descoberta: &Descoberta, controle: bool, sem_limitrofe: bool) -> Agenda {
    let mut a = Agenda::default();
    for (estrato, lista) in descoberta {
        for &(c, e) in lista {
            if controle || matches!(e, Efeito::Melhora(_)) {
                a.confirmacao.entry(estrato.clone()).or_default().push(c);
            } else if matches!(e, Efeito::Limitrofe(_))
                && elegivel_limitrofe(c, controle, sem_limitrofe)
            {
                a.limitrofe.entry(estrato.clone()).or_default().push(c);
            }
        }
    }
    a
}

/// Valores de uma métrica nas sessões.
fn valores(s: &[Sessao], f: fn(&Sessao) -> Option<f64>) -> Vec<f64> {
    s.iter().filter_map(f).collect()
}

/// O candidato nunca sai no corte? Rejulgamentos, controles, compostos e
/// `--sem-corte` (PRD §6.1).
pub fn isento_do_corte(nome: &str, controle: bool, sem_corte: bool) -> bool {
    sem_corte || controle || candidatos::rejulga(nome).is_some() || candidatos::eh_composto(nome)
}

/// Fica no corte (PRD §6.1)? [`ainda_pode_mudar`] ou
/// [`ainda_pode_limitrofe`].
pub fn fica_no_corte(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> bool {
    ainda_pode_mudar(base, cand, fora) || ainda_pode_limitrofe(base, cand, fora)
}

/// O candidato ainda pode disparar a rodada limítrofe (PRD §6.1, §6.6)?
/// Alguma métrica do veredito fora dos grupos `fora` com todas as sessões na
/// mesma direção ([`relatorio::mesma_direcao`]). A magnitude (≥ 1 %) não
/// entra: corta menos, nunca mais.
pub fn ainda_pode_limitrofe(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> bool {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa && !fora.contains(g))
        .any(|(_, f, maior, _)| {
            relatorio::mesma_direcao(&valores(base, *f), &valores(cand, *f), *maior)
        })
}

/// O candidato ainda pode, em 4 contra 4, chegar a melhora (p ≤ 1/70) ou a
/// piora (p ≤ 1/20) em alguma métrica do veredito fora dos grupos `fora`? A
/// magnitude (≥ 2 % / ≥ 1 %) não entra: corta menos, nunca mais. Com menos de
/// 2 sessões válidas de um lado não há como julgar: fica.
pub fn ainda_pode_mudar(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> bool {
    let n = BLOCOS as usize;
    if base.len() < CORTE as usize || cand.len() < CORTE as usize {
        return true;
    }
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa && !fora.contains(g))
        .any(|(_, f, maior, _)| {
            let (b, c) = (valores(base, *f), valores(cand, *f));
            !b.is_empty()
                && !c.is_empty()
                && (ainda_pode(&b, &c, n, n, *maior, ALFA_DESCOBERTA)
                    || ainda_pode(&b, &c, n, n, !*maior, ALFA_DANO))
        })
}

/// Decisões anteriores (`decisoes.json`, `decisoes-bevy.json` e
/// `decisoes-conjuntas.json`).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Decidido {
    pub decisao: Decisao,
    pub execucao: String,
    pub cena: String,
    /// Decisão conjunta (`decidir`): as cenas de todas as execuções juntadas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cenas: Vec<String>,
    /// `"limitrofe"` quando o Promover saiu pela rodada limítrofe (PRD §6.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rodada: Option<String>,
    /// Veredito de “sem piora” do `decidir`; ausente nas decisões antigas e
    /// nas do `auto`. Não entra na decisão.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sem_piora: Option<SemPiora>,
}

impl Decidido {
    /// Decisão de um candidato, com a rodada tirada dos efeitos dele
    /// ([`relatorio::rodada`]).
    pub fn novo(
        decisao: Decisao,
        efeitos: &[Efeito],
        execucao: String,
        cena: String,
        cenas: Vec<String>,
    ) -> Self {
        Self {
            decisao,
            execucao,
            cena,
            cenas,
            rodada: relatorio::rodada(decisao, efeitos).map(str::to_owned),
            sem_piora: None,
        }
    }

    /// A mesma decisão, com o veredito de “sem piora”.
    pub fn com_sem_piora(self, sem_piora: SemPiora) -> Self {
        Self {
            sem_piora: Some(sem_piora),
            ..self
        }
    }

    /// Decisão final tomada com medições desta cena?
    pub fn fechado_na_cena(&self, cena: &str) -> bool {
        (self.cena == cena || self.cenas.iter().any(|c| c == cena))
            && matches!(
                self.decisao,
                Decisao::Promover | Decisao::Descartar | Decisao::SemEfeito
            )
    }
}

pub fn ler_decisoes(arquivo: &str) -> BTreeMap<String, Decidido> {
    std::fs::read(Path::new(PASTA).join(arquivo))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn gravar_decisoes(arquivo: &str, d: &BTreeMap<String, Decidido>) -> Result<(), String> {
    let p = Path::new(PASTA).join(arquivo);
    std::fs::write(&p, serde_json::to_vec_pretty(d).unwrap_or_default())
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// Candidatos padrão do simulador: sem os arquivados (a não ser com `tudo`),
/// sem os de cenário que ele não tem e sem os já decididos na cena dele
/// (`decididos`, do próprio simulador, ou `conjuntas`, do `decidir`);
/// rejulgamentos sempre entram.
pub fn padrao(
    sim: Simulador,
    tudo: bool,
    decididos: &BTreeMap<String, Decidido>,
    conjuntas: &BTreeMap<String, Decidido>,
) -> Vec<&'static str> {
    let cena = sim.cena();
    candidatos::nomes_auto(tudo)
        .into_iter()
        .filter(|n| candidatos::candidato(n).is_some_and(|c| sim.cenarios().contains(&c.cenario)))
        .filter(|n| {
            tudo || candidatos::rejulga(n).is_some()
                || ![decididos, conjuntas]
                    .iter()
                    .any(|d| d.get(*n).is_some_and(|d| d.fechado_na_cena(cena)))
        })
        .collect()
}

/// Constantes do critério, para o `meta.json`.
pub fn criterio() -> Value {
    json!({
        "GANHO_MINIMO": relatorio::GANHO_MINIMO,
        "GANHO_MINIMO_LIMITROFE": relatorio::GANHO_MINIMO_LIMITROFE,
        "SESSOES_LIMITROFE": SESSOES_LIMITROFE,
        "DANO_MINIMO": relatorio::DANO_MINIMO,
        "MIN_SESSOES": relatorio::MIN_SESSOES,
        "ALFA_DESCOBERTA": ALFA_DESCOBERTA,
        "ALFA_DANO": ALFA_DANO,
        "ALFA_CONFIRMA": ALFA_CONFIRMA,
        "BLOCOS": BLOCOS,
        "CORTE": CORTE,
        "CASAMENTO_MINIMO": quadros::CASAMENTO_MINIMO,
        "COBERTURA_MINIMA": quadros::COBERTURA_MINIMA,
        "SEM_VSYNC_MINIMO": quadros::SEM_VSYNC_MINIMO,
        "TEARING_MINIMO": quadros::TEARING_MINIMO,
        "PRIMEIRO_PLANO_MINIMO": quadros::PRIMEIRO_PLANO_MINIMO,
    })
}

/// O que entra no `meta.json` de uma execução.
pub struct EntradaMeta<'a> {
    pub commit: String,
    pub driver: String,
    pub gpu: String,
    pub lista: &'a [&'static str],
    pub o: &'a Opcoes,
    /// Campos que vêm do ambiente ([`Base::meta`]): `regras`, `capacidades`,
    /// `tela`, `frametune`.
    pub ambiente: Value,
}

/// Campos do `meta.json` que vêm do ambiente.
pub const CAMPOS_AMBIENTE: [&str; 4] = ["regras", "capacidades", "tela", "frametune"];

/// `meta.json` de uma execução (função pura).
pub fn montar_meta(e: &EntradaMeta<'_>) -> Value {
    let o = e.o;
    let bevy = o.sim == Simulador::Bevy;
    let mut m = json!({
        "commit": e.commit,
        "driver": e.driver,
        "gpu": e.gpu,
        "simulador": o.sim.nome(),
        "cena": o.cena(),
        "candidatos": e.lista,
        "apis": o.apis,
        "uteis": o.uteis,
        "ciclo": o.ciclo,
        "semente": o.semente,
        "latencia": if bevy { json!(o.latencia()) } else { Value::Null },
        "pipeline": if bevy { json!(o.pipeline()) } else { Value::Null },
        "controle": o.controle,
        "sem_corte": o.sem_corte,
        "sem_limitrofe": o.sem_limitrofe,
        "base_de": o.base_de,
        "mascara": relatorio::mascara_json(o.sim.mascara()),
        "criterio": criterio(),
    });
    for k in CAMPOS_AMBIENTE {
        m[k] = e.ambiente.get(k).cloned().unwrap_or(Value::Null);
    }
    // Com --base-de: as regras da árvore, que os compostos ligam.
    if let Some(v) = e.ambiente.get("regras_compostos") {
        m["regras_compostos"] = v.clone();
    }
    m
}

/// Marca de [`commit_da_arvore`] com `crates/` ou `regras/` fora do commit.
pub(crate) const MUDANCAS: &str = "+mudanças";

/// Commit da árvore; com código ou regras fora do commit a execução não é
/// reproduzível só pelo hash, e ele leva [`MUDANCAS`].
pub(crate) fn commit_da_arvore() -> String {
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let sujo = Command::new("git")
        .args(["status", "--porcelain", "--", "crates", "regras"])
        .output()
        .is_ok_and(|o| !o.stdout.is_empty());
    if sujo {
        format!("{commit}{MUDANCAS}")
    } else {
        commit
    }
}

/// (Driver, GPU) pela NVAPI; vazios quando ela não responde.
pub(crate) fn driver_e_gpu() -> (String, String) {
    match nvt_drs::NvApi::load() {
        Ok(api) => (
            api.driver_version()
                .map(|v| format!("{}.{:02}", v.major(), v.minor()))
                .unwrap_or_default(),
            api.physical_gpus()
                .ok()
                .and_then(|g| g.first().map(|g| g.name.clone()))
                .unwrap_or_default(),
        ),
        Err(_) => (String::new(), String::new()),
    }
}

fn gravar_meta(pasta: &Path, lista: &[&'static str], o: &Opcoes, base: &Base) -> Value {
    let (driver, gpu) = driver_e_gpu();
    let m = montar_meta(&EntradaMeta {
        commit: commit_da_arvore(),
        driver,
        gpu,
        lista,
        o,
        ambiente: base.meta(),
    });
    let _ = std::fs::write(
        pasta.join("meta.json"),
        serde_json::to_vec_pretty(&m).unwrap_or_default(),
    );
    m
}

/// Hz do monitor registrado no `meta.json` (`tela.hz`, ou `hz` direto).
pub fn hz_do_meta(m: &Value) -> Option<u64> {
    m.pointer("/tela/hz")
        .or_else(|| m.get("hz"))
        .and_then(Value::as_u64)
}

/// `(sha_settings, sha_base)` das regras aplicadas numa execução.
pub fn sha_regras(m: &Value) -> Option<(&str, &str)> {
    Some((
        m.pointer("/regras/sha_settings")?.as_str()?,
        m.pointer("/regras/sha_base")?.as_str()?,
    ))
}

/// Uma execução anterior entra no histórico da regressão? Mesma cena e GPU,
/// mesmo Hz (ausente = compatível) e mesmo sha das regras (ausente =
/// incompatível).
pub fn comparavel(atual: &Value, anterior: &Value) -> bool {
    let igual = |k: &str| atual.get(k) == anterior.get(k);
    let hz = match (hz_do_meta(atual), hz_do_meta(anterior)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    };
    let regras = matches!((sha_regras(atual), sha_regras(anterior)), (Some(a), Some(b)) if a == b);
    igual("cena") && igual("gpu") && hz && regras
}

/// Opções comuns de `auto`, `checar` e `calibrar`.
pub fn opcoes(args: &[String]) -> Result<Opcoes, String> {
    let tem = |n: &str| args.iter().any(|a| a == n);
    let num = |n: &str, p: u32| -> Result<u32, String> {
        opcao(args, n).map_or(Ok(p), |v| {
            v.parse().map_err(|_| format!("{n} precisa ser um número"))
        })
    };
    let sim = match opcao(args, "--sim") {
        Some(v) => Simulador::de_nome(&v)?,
        None if tem("--sim") => return Err("--sim precisa de um valor (nvt-sim ou bevy)".into()),
        None => Simulador::NvtSim,
    };
    let apis: Vec<String> = match opcao(args, "--apis") {
        Some(v) => v.split(',').map(|a| a.trim().to_owned()).collect(),
        None => sim.apis().iter().map(|a| a.to_string()).collect(),
    };
    if let Some(a) = apis.iter().find(|a| !sim.apis().contains(&a.as_str())) {
        return Err(format!(
            "API “{a}” não roda no {} (use {})",
            sim.nome(),
            sim.apis().join(",")
        ));
    }
    let latencia = match opcao(args, "--latencia") {
        Some(v) => Some(
            v.parse::<u32>()
                .ok()
                .filter(|l| (1..=2).contains(l))
                .ok_or("--latencia precisa ser 1 ou 2")?,
        ),
        None if tem("--latencia") => return Err("--latencia precisa ser 1 ou 2".into()),
        None => None,
    };
    let pipeline = tem("--pipeline");
    if sim != Simulador::Bevy && (latencia.is_some() || pipeline) {
        return Err("--latencia e --pipeline só valem com --sim bevy".into());
    }
    let uteis = num("--uteis", UTEIS_PADRAO)?;
    if uteis < 4 {
        return Err("--uteis precisa ser 4 ou mais".into());
    }
    let semente = match opcao(args, "--semente") {
        Some(v) => v.parse().map_err(|_| "--semente precisa ser um número")?,
        None => SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64),
    };
    let base_de = match opcao(args, "--base-de") {
        Some(v) if !v.starts_with("--") => Some(v),
        _ if tem("--base-de") => {
            return Err("--base-de precisa de uma revisão (ex.: 3eb74b8)".into());
        }
        _ => None,
    };
    Ok(Opcoes {
        sim,
        uteis,
        ciclo: num("--ciclo", CICLO_PADRAO)?.max(1),
        apis,
        semente,
        latencia,
        pipeline,
        controle: tem("--controle"),
        sem_corte: tem("--sem-corte"),
        sem_limitrofe: tem("--sem-limitrofe"),
        base_de,
    })
}

/// Compostos só fazem sentido contra outra revisão (`--base-de`).
pub fn conferir_compostos(lista: &[&'static str], o: &Opcoes) -> Result<(), String> {
    match lista.iter().find(|c| candidatos::eh_composto(c)) {
        Some(c) if o.base_de.is_none() => Err(format!(
            "“{c}” compara as regras da árvore com as de outra revisão: use --base-de <rev> (ex.: 3eb74b8)"
        )),
        _ => Ok(()),
    }
}

/// Nomes pedidos (argumentos antes da primeira opção).
fn pedidos(args: &[String]) -> Vec<String> {
    args.iter()
        .take_while(|a| !a.starts_with("--"))
        .cloned()
        .collect()
}

/// Candidatos pelo nome, só de cenários que o simulador tem. O nome de um lote da
/// varredura (`lote-1`…`lote-8`, `lote-r`, `lote-r2`, `lote-w1`; `varredura.rs`) vale
/// pelos candidatos dele.
fn por_nome(pedidos: &[String], sim: Simulador) -> Result<Vec<&'static str>, String> {
    let mut v = Vec::new();
    for p in pedidos {
        let lista: Vec<&'static Candidato> = match varredura::lote_por_nome(p) {
            Some(l) => l.iter().collect(),
            None => vec![
                candidatos::candidato(p).ok_or_else(|| format!("candidato desconhecido “{p}”"))?,
            ],
        };
        for c in lista {
            if !sim.cenarios().contains(&c.cenario) {
                return Err(format!(
                    "“{}” é do cenário {}, que só o nvt-sim tem",
                    c.nome,
                    c.cenario.nome()
                ));
            }
            if !v.contains(&c.nome) {
                v.push(c.nome);
            }
        }
    }
    Ok(v)
}

fn tempo(inicio: Instant) -> String {
    let s = inicio.elapsed().as_secs();
    format!("{} min {:02} s", s / 60, s % 60)
}

pub(crate) fn conferir_nada_ligado() -> Result<(), String> {
    match candidatos::estado(Path::new(PASTA))? {
        Some(c) => Err(format!(
            "“{c}” ainda está ligado: rode `nvt-medir voltar` antes"
        )),
        None => Ok(()),
    }
}

pub fn rodar(args: &[String]) -> Result<(), String> {
    let o = opcoes(args)?;
    let tudo = args.iter().any(|a| a == "--tudo");
    let pedidos = pedidos(args);
    let lista: Vec<&'static str> = if args.iter().any(|a| a == "--regressao") {
        Vec::new()
    } else if pedidos.is_empty() || pedidos.iter().any(|p| p == "todos") {
        padrao(
            o.sim,
            tudo,
            &ler_decisoes(o.sim.arquivo_decisoes()),
            &ler_decisoes(DECISOES_CONJUNTAS),
        )
    } else {
        por_nome(&pedidos, o.sim)?
    };
    conferir_compostos(&lista, &o)?;
    let estratos = estratos(&lista, &o.apis);
    let (_, min_max, min_tipico) = estimativa(&estratos, &o);

    if args.iter().any(|a| a == "--plano") {
        // Só a agenda: não compila o simulador nem lê ou grava o ambiente.
        print!("{}", texto_plano(&o, &estratos));
        return Ok(());
    }

    // Conferências antes de mexer em qualquer coisa.
    conferir_nada_ligado()?;
    let inicio = Instant::now();
    let mut base = Base::abrir(o.sim, o.base_de.as_deref())?;
    let mut pasta_exec = None;
    let r = executar(
        &o,
        &lista,
        &estratos,
        &mut base,
        (min_tipico, min_max),
        &mut pasta_exec,
    );
    // A base volta sempre, também depois de erro.
    let fechado = base.fechar();
    registrar_fim(pasta_exec.as_deref(), &r, &fechado);
    let execucao = r?;
    fechado?;

    // Relatório, regressão e decisões.
    let mut texto = relatorio::texto(&execucao)?;
    texto.push_str(&regressao_execucao(&execucao, &o.apis)?);
    let efeitos = relatorio::efeitos(&execucao)?;
    let decisoes = relatorio::decisoes_de(&efeitos);
    let nome_exec = execucao
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(rev) = &o.base_de {
        // A base não é a da árvore: nada vira decisão nem proposta.
        texto.push_str(&format!(
            "\n--base-de {rev}: decisões não gravadas e sem proposta; valide com `nvt-medir decidir {nome_exec}:<apis> --validacao`\n"
        ));
    } else {
        let arquivo = o.sim.arquivo_decisoes();
        let mut decididos = ler_decisoes(arquivo);
        for (c, d) in &decisoes {
            let e: Vec<Efeito> = efeitos
                .get(c)
                .into_iter()
                .flatten()
                .map(|(_, e)| *e)
                .collect();
            decididos.insert(
                c.clone(),
                Decidido::novo(*d, &e, nome_exec.clone(), o.cena(), Vec::new()),
            );
        }
        let _ = gravar_decisoes(arquivo, &decididos);
        texto.push_str(&crate::promocao::gerar(&execucao, &decisoes)?);
    }
    texto.push_str(&format!("\ntempo total: {}\n", tempo(inicio)));
    std::fs::write(execucao.join("relatorio.txt"), &texto)
        .map_err(|e| format!("relatorio.txt: {e}"))?;
    println!("\n{texto}");
    Ok(())
}

/// Registra no `erro.txt` da execução o motivo de um erro no meio e se o
/// ambiente foi desfeito (o relatório da execução abortada).
fn registrar_fim<T>(pasta: Option<&Path>, r: &Result<T, String>, fechado: &Result<(), String>) {
    let (Some(p), Err(e)) = (pasta, r) else {
        return;
    };
    let desfeito = match fechado {
        Ok(()) => "ambiente desfeito: DRS e registro iguais aos de antes".to_owned(),
        Err(f) => format!("o Desfazer falhou ({f}): rode `nvt-medir voltar`"),
    };
    let _ = std::fs::write(
        p.join("erro.txt"),
        format!("execução abortada: {e}\n{desfeito}\n"),
    );
}

/// Compila, cria a execução (a pasta vai para `pasta_exec`), prepara o
/// cenário `jogo` e mede. Devolve a pasta da execução.
fn executar(
    o: &Opcoes,
    lista: &[&'static str],
    estratos: &[Estrato],
    base: &mut Base,
    (min_tipico, min_max): (f64, f64),
    pasta_exec: &mut Option<PathBuf>,
) -> Result<PathBuf, String> {
    let sim = o.sim.compilar()?;
    let execucao = execucoes().join(carimbo());
    std::fs::create_dir_all(&execucao).map_err(|e| format!("{}: {e}", execucao.display()))?;
    *pasta_exec = Some(execucao.clone());
    gravar_meta(&execucao, lista, o, base);
    println!(
        "execução {} · {} · {} estratos · típico ~{min_tipico:.0} min (pior caso ~{min_max:.0} min) · não use o PC até o fim",
        execucao.display(),
        o.sim.nome(),
        estratos.len()
    );
    let mut medido = Ok(());
    if estratos.iter().any(|e| e.cenario == Cenario::Jogo) {
        medido = base.preparar_jogo(&sim);
    }
    if medido.is_ok() {
        medido = Rodada::nova(&sim, &execucao, o, base).medir(estratos);
    }
    medido.map(|_| execucao)
}

/// Checagem rápida: uma sessão curta de cada candidato pedido (padrão: os do
/// `auto`, sem pular os decididos) e da base de cada estrato, para ver se
/// cada modo do simulador e cada ajuste pegou. Por linha: junção, primeiro
/// plano, V-Sync, tearing, modo, Hz, prioridade, recursos de jogo e exe; a
/// sessão que a trava recusa sai marcada RECUSADA com o motivo.
pub fn checar(args: &[String]) -> Result<(), String> {
    let mut o = opcoes(args)?;
    if opcao(args, "--uteis").is_none() {
        o.uteis = 4;
    }
    let pedidos = pedidos(args);
    let lista = if pedidos.is_empty() {
        padrao(o.sim, false, &BTreeMap::new(), &BTreeMap::new())
    } else {
        por_nome(&pedidos, o.sim)?
    };
    conferir_compostos(&lista, &o)?;
    let estratos = estratos(&lista, &o.apis);
    conferir_nada_ligado()?;
    let mut base = Base::abrir(o.sim, o.base_de.as_deref())?;
    let r = checar_com(&o, &lista, &estratos, &mut base);
    let fechado = base.fechar();
    let t = r?;
    fechado?;
    println!("\n{t}");
    Ok(())
}

fn checar_com(
    o: &Opcoes,
    lista: &[&'static str],
    estratos: &[Estrato],
    base: &mut Base,
) -> Result<String, String> {
    let sim = o.sim.compilar()?;
    let execucao = execucoes().join(format!("checagem-{}", carimbo()));
    std::fs::create_dir_all(&execucao).map_err(|e| e.to_string())?;
    gravar_meta(&execucao, lista, o, base);
    if estratos.iter().any(|e| e.cenario == Cenario::Jogo) {
        base.preparar_jogo(&sim)?;
    }
    let vivos: BTreeMap<String, Vec<&'static str>> = estratos
        .iter()
        .map(|e| (e.rotulo(), e.candidatos.clone()))
        .collect();
    let mut rodada = Rodada::nova(&sim, &execucao, o, base);
    let hz_meta = rodada.hz_meta;
    rodada.passada(1, 1, estratos, &vivos, None)?;
    let mut t = String::new();
    for e in estratos {
        let pasta = e.pasta(&execucao);
        let motivos: BTreeMap<String, String> = relatorio::ler(&pasta)?
            .recusadas
            .into_iter()
            .map(|r| (r.sessao, r.motivo))
            .collect();
        let mut arquivos: Vec<PathBuf> = std::fs::read_dir(&pasta)
            .map_err(|x| x.to_string())?
            .filter_map(|x| x.ok().map(|x| x.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        arquivos.sort();
        for j in arquivos {
            t.push_str(&linha_checagem(&e.rotulo(), &j, &motivos, hz_meta));
            t.push('\n');
        }
    }
    for (chave, motivo) in relatorio::instaveis(&execucao) {
        t.push_str(&format!("{chave}: INSTÁVEL ({motivo})\n"));
    }
    std::fs::write(execucao.join("relatorio.txt"), &t).map_err(|e| e.to_string())?;
    Ok(t)
}

fn pct(x: Option<f64>) -> String {
    x.map_or("—".into(), |v| format!("{:.1}%", v * 100.0))
}

/// Uma linha do `checar` (M11).
fn linha_checagem(
    estrato: &str,
    json: &Path,
    motivos: &BTreeMap<String, String>,
    hz_meta: Option<u32>,
) -> String {
    let nome = json
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sessao = nome.trim_end_matches(".recusada");
    let resumo = std::fs::read_to_string(json)
        .ok()
        .and_then(|t| quadros::Resumo::de_json(&t).ok());
    let mut l = format!("{estrato:<14} {sessao:<30}");
    match relatorio::diagnostico(&json.with_extension("csv")) {
        Ok((_, m)) => l.push_str(&format!(
            " casamento {} · cobertura {} · sem V-Sync {} · AllowsTearing {} · modo {} · {} quadros · entrada→tela {}",
            pct(Some(m.casamento)),
            pct(Some(m.cobertura)),
            pct(m.sem_vsync),
            pct(m.tearing),
            m.modo,
            m.ft.len(),
            m.entrada_media
                .map_or("—".into(), |v| format!("{v:.2} ms"))
        )),
        Err(e) => l.push_str(&format!(" {e}")),
    }
    if let Some(r) = &resumo {
        let alta = match r.prioridade {
            Some(PRIORIDADE_ALTA) => " (alta)",
            Some(PRIORIDADE_ACIMA_NORMAL) => " (acima do normal)",
            _ => "",
        };
        l.push_str(&format!(
            " · primeiro plano {} · {} · prioridade 0x{:X}{alta} · recursos de jogo {} · exe {}",
            r.primeiro_plano.map_or("—".into(), |p| format!("{p:.2}")),
            r.hz.or(hz_meta)
                .map_or("Hz —".into(), |h| format!("{h} Hz")),
            r.prioridade.unwrap_or(0),
            r.recursos_jogo.map_or("?".into(), |b| b.to_string()),
            r.exe
        ));
    }
    if nome.ends_with(".recusada") {
        l.push_str(&format!(
            " · RECUSADA: {}",
            motivos.get(sessao).map_or("?", String::as_str)
        ));
    }
    l
}

/// Calibração: `n` bases curtas por API, e a variação entre elas.
pub fn calibrar(args: &[String]) -> Result<(), String> {
    let o = opcoes(args)?;
    let n: u32 = opcao(args, "--sessoes").map_or(Ok(8), |v| {
        v.parse().map_err(|_| "--sessoes precisa ser um número")
    })?;
    conferir_nada_ligado()?;
    let mut base = Base::abrir(o.sim, o.base_de.as_deref())?;
    let r = calibrar_com(&o, n, &mut base);
    let fechado = base.fechar();
    let t = r?;
    fechado?;
    println!("{t}");
    Ok(())
}

fn calibrar_com(o: &Opcoes, n: u32, base: &mut Base) -> Result<String, String> {
    let sim = o.sim.compilar()?;
    let execucao = execucoes().join(format!("calibracao-{}", carimbo()));
    std::fs::create_dir_all(&execucao).map_err(|e| e.to_string())?;
    gravar_meta(&execucao, &[], o, base);
    let estratos: Vec<Estrato> = o
        .apis
        .iter()
        .map(|a| Estrato {
            cenario: Cenario::Livre,
            api: a.clone(),
            candidatos: Vec::new(),
        })
        .collect();
    let vivos: BTreeMap<String, Vec<&'static str>> =
        estratos.iter().map(|e| (e.rotulo(), Vec::new())).collect();
    let mut rodada = Rodada::nova(&sim, &execucao, o, base);
    for e in &estratos {
        let tmp = execucao.join(format!("aquecimento-{}.csv", e.api));
        rodada.base.antes_da_sessao(&e.api)?;
        rodada
            .sessao(Cenario::Livre, &e.api, &tmp, 1, 20)
            .map_err(|f| format!("aquecimento: {}", f.texto()))?;
    }
    for p in 1..=n {
        rodada.passada(p, n, &estratos, &vivos, None)?;
    }
    let mut t = format!(
        "calibração ({}): {n} bases de {} s por API\n",
        o.sim.nome(),
        o.uteis
    );
    for e in &estratos {
        let l = relatorio::ler(&e.pasta(&execucao))?;
        let base = l.grupos.get("base").cloned().unwrap_or_default();
        t.push_str(&format!("{}:\n", e.api));
        if !l.recusadas.is_empty() {
            t.push_str(&format!("  {} sessões recusadas\n", l.recusadas.len()));
        }
        for (nome, f, _, g) in METRICAS {
            if g == Grupo::Informativa {
                continue;
            }
            let v = valores(&base, f);
            if v.len() < 2 {
                continue;
            }
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let dp = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt();
            t.push_str(&format!("  {nome:<22} CV {:>5.2}%\n", dp / m * 100.0));
        }
    }
    std::fs::write(execucao.join("relatorio.txt"), &t).map_err(|e| e.to_string())?;
    Ok(t)
}

/// Passadas a mais que [`medir_boot`] faz quando a trava recusa sessões.
pub(crate) const PASSADAS_EXTRAS: u32 = 3;

/// Opções de um boot de campanha: a cena fixada nas APIs que o simulador
/// decide.
fn opcoes_boot(sim: Simulador, semente: u64) -> Opcoes {
    Opcoes {
        sim,
        uteis: UTEIS_PADRAO,
        ciclo: CICLO_PADRAO,
        apis: sim
            .apis_decisivas()
            .iter()
            .map(|a| (*a).to_owned())
            .collect(),
        semente,
        latencia: None,
        pipeline: false,
        controle: false,
        sem_corte: false,
        sem_limitrofe: false,
        base_de: None,
    }
}

/// Um simulador num boot de uma campanha com reinício (`reinicio.rs`):
/// aquecimento e `n` bases válidas do cenário `livre` em cada API que ele
/// decide, em `pasta/livre/<api>/`. O lado da campanha já está no Windows:
/// aqui só há bases.
pub(crate) fn medir_boot(sim: Simulador, pasta: &Path, semente: u64, n: u32) -> Result<(), String> {
    let o = opcoes_boot(sim, semente);
    conferir_nada_ligado()?;
    let mut base = Base::abrir(sim, None)?;
    let r = medir_boot_com(&o, pasta, n, &mut base);
    let fechado = base.fechar();
    r?;
    fechado
}

fn medir_boot_com(o: &Opcoes, pasta: &Path, n: u32, base: &mut Base) -> Result<(), String> {
    let sim = o.sim.compilar()?;
    std::fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    gravar_meta(pasta, &[], o, base);
    let estratos = estratos(&[], &o.apis);
    let vivos: BTreeMap<String, Vec<&'static str>> =
        estratos.iter().map(|e| (e.rotulo(), Vec::new())).collect();
    let mut rodada = Rodada::nova(&sim, pasta, o, base);
    rodada.aquecer(&estratos)?;
    let mut faltam = n;
    for p in 1..=n + PASSADAS_EXTRAS {
        rodada.passada(p, n, &estratos, &vivos, None)?;
        faltam = 0;
        for e in &estratos {
            let validas = relatorio::sessoes(&e.pasta(pasta))?
                .get("base")
                .map_or(0, Vec::len) as u32;
            faltam = faltam.max(n.saturating_sub(validas));
        }
        if faltam == 0 {
            return Ok(());
        }
    }
    Err(format!(
        "{}: faltam {faltam} sessões válidas depois de {PASSADAS_EXTRAS} passadas a mais",
        o.sim.nome()
    ))
}

/// Segundos estimados de [`medir_boot`], sem recusas.
pub(crate) fn segundos_do_boot(sim: Simulador, n: u32) -> f64 {
    let apis = sim.apis_decisivas().len() as f64;
    let custo = sim.custo_sessao();
    let aquecer = f64::from(AQUECER_EXECUCAO) + (apis - 1.0) * 10.0 + apis * (1.0 + custo);
    // 1,5 s: a captura do PresentMon começa antes de cada passada.
    let passada = apis * (f64::from(AQUECER_SESSAO + UTEIS_PADRAO) + custo) + 1.5;
    aquecer + f64::from(n) * passada
}

/// Base do cenário `livre` em cada API contra as execuções anteriores
/// comparáveis ([`comparavel`]).
fn regressao_execucao(execucao: &Path, apis: &[String]) -> Result<String, String> {
    let meta_atual = relatorio::ler_meta(execucao).unwrap_or_default();
    let mut anteriores: Vec<PathBuf> = std::fs::read_dir(execucoes())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_dir()
                && p.as_path() < execucao
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.chars().next().is_some_and(|c| c.is_ascii_digit()))
                && relatorio::ler_meta(p).is_some_and(|m| comparavel(&meta_atual, &m))
        })
        .collect();
    anteriores.sort();
    let mut t = String::new();
    for api in apis {
        let pasta_api = |p: &Path| p.join("livre").join(api);
        let atual = relatorio::sessoes(&pasta_api(execucao))?
            .remove("base")
            .unwrap_or_default();
        if atual.is_empty() {
            continue;
        }
        // Bases das execuções anteriores (as 5 mais recentes).
        let mut historico: Vec<(String, Vec<Sessao>)> = Vec::new();
        for p in anteriores.iter().rev().take(5) {
            if let Some(b) = relatorio::sessoes(&pasta_api(p))?.remove("base") {
                let nome = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                historico.push((nome, b));
            }
        }
        let Some((nome, ultima)) = historico.first() else {
            t.push_str(&format!(
                "\n{api}: sem execução anterior comparável (mesma cena, GPU, Hz e regras), sem histórico.\n"
            ));
            continue;
        };
        // Amplitude entre execuções: (máx − mín) / mediana das medianas.
        let amplitude = |metrica: &str| -> f64 {
            let Some((_, f, _, _)) = METRICAS.iter().find(|(n, ..)| *n == metrica) else {
                return 0.0;
            };
            let meds: Vec<f64> = historico
                .iter()
                .map(|(_, s)| valores(s, *f))
                .filter(|v| !v.is_empty())
                .map(relatorio::mediana)
                .collect();
            if meds.len() < 2 {
                return 0.0;
            }
            let (min, max) = meds
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
            (max - min) / relatorio::mediana(meds) * 100.0
        };
        let (linhas, piorou) = relatorio::regressao(ultima, &atual, amplitude);
        t.push_str(&format!(
            "\n{api}: base contra a execução anterior ({nome})\n"
        ));
        for l in linhas {
            t.push_str(&l);
            t.push('\n');
        }
        t.push_str(if piorou {
            "REGRESSÃO: a base piorou desde a execução anterior (confirme com outra execução).\n"
        } else {
            "sem regressão.\n"
        });
    }
    Ok(t)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn o() -> Opcoes {
        Opcoes {
            sim: Simulador::NvtSim,
            uteis: UTEIS_PADRAO,
            ciclo: CICLO_PADRAO,
            apis: crate::APIS.iter().map(|a| a.to_string()).collect(),
            semente: 7,
            latencia: None,
            pipeline: false,
            controle: false,
            sem_corte: false,
            sem_limitrofe: false,
            base_de: None,
        }
    }

    fn o_bevy() -> Opcoes {
        Opcoes {
            sim: Simulador::Bevy,
            apis: vec!["dx12".into(), "vulkan".into()],
            ..o()
        }
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    fn vazio() -> BTreeMap<String, Decidido> {
        BTreeMap::new()
    }

    #[test]
    fn carimbo_tem_o_formato() {
        let c = carimbo();
        assert_eq!(c.len(), 15);
        assert_eq!(&c[8..9], "-");
        assert!(c.starts_with("20"));
    }

    #[test]
    fn ordem_inverte_na_passada_seguinte() {
        let mut s = Sorteio::novo(42);
        let mut m = BTreeMap::new();
        let r = ["base", "a", "b", "c"];
        let p1 = ordem("livre/dx11", &r, &mut m, &mut s, 1);
        // Outro estrato com os mesmos rótulos não atrapalha.
        let outro = ordem("livre/dx12", &r, &mut m, &mut s, 1);
        let mut p2 = ordem("livre/dx11", &r, &mut m, &mut s, 2);
        p2.reverse();
        assert_eq!(p1, p2);
        let mut o2 = ordem("livre/dx12", &r, &mut m, &mut s, 2);
        o2.reverse();
        assert_eq!(outro, o2);
        let mut todos = p1.clone();
        todos.sort();
        assert_eq!(todos, ["a", "b", "base", "c"]);
        // Com um candidato cortado, sorteia de novo.
        let p3 = ordem("livre/dx11", &["base", "a"], &mut m, &mut s, 4);
        assert_eq!(p3.len(), 2);
    }

    #[test]
    fn estratos_do_padrao() {
        let lista = padrao(Simulador::NvtSim, false, &vazio(), &vazio());
        let e = estratos(&lista, &o().apis);
        let nomes: Vec<String> = e.iter().map(Estrato::rotulo).collect();
        assert_eq!(
            nomes,
            [
                "livre/dx11",
                "livre/dx12",
                "livre/vulkan",
                "jogo/dx11",
                "jogo/dx12",
                "jogo/vulkan",
            ]
        );
        let jogo = e.iter().find(|x| x.cenario == Cenario::Jogo).unwrap();
        assert_eq!(
            jogo.candidatos,
            [
                "prioridade-alta-jogo",
                "prioridade-acima-normal-jogo",
                "platform-boost-jogo",
                "sem-energia-por-jogo"
            ]
        );
        // Pedido pelo nome, o cenário legado aparece.
        let e = estratos(&["owg-on"], &o().apis);
        assert!(e.iter().any(|x| x.rotulo() == "legado/dx11"));
    }

    #[test]
    fn estratos_do_bevy() {
        let lista = padrao(Simulador::Bevy, false, &vazio(), &vazio());
        let e = estratos(&lista, &o_bevy().apis);
        let nomes: Vec<String> = e.iter().map(Estrato::rotulo).collect();
        assert_eq!(
            nomes,
            ["livre/dx12", "livre/vulkan", "jogo/dx12", "jogo/vulkan"]
        );
        assert!(e.iter().all(|x| x.cenario != Cenario::Legado));
        // Mesmo com tudo, nenhum legado nem candidato só de DX11.
        let lista = padrao(Simulador::Bevy, true, &vazio(), &vazio());
        assert!(
            estratos(&lista, &o_bevy().apis)
                .iter()
                .all(|x| x.cenario != Cenario::Legado && x.api != "dx11")
        );
        // Legado pedido pelo nome: erro.
        assert!(por_nome(&["owg-on".into()], Simulador::Bevy).is_err());
        assert!(por_nome(&["owg-on".into()], Simulador::NvtSim).is_ok());
    }

    #[test]
    fn lote_da_varredura_pelo_nome() {
        // O nome do lote vale pelos candidatos dele, na ordem, sem repetir.
        let l = por_nome(&["lote-2".into(), "drs-20d690f8-0".into()], Simulador::Bevy).unwrap();
        let esperado: Vec<&str> = varredura::lote_por_nome("lote-2")
            .unwrap()
            .iter()
            .map(|c| c.nome)
            .collect();
        assert_eq!(l, esperado);
        // Lote só de Vulkan: no Bevy, a base do DX12 (regressão) e os candidatos no Vulkan.
        let e = estratos(&l, &o_bevy().apis);
        let r: Vec<(String, usize)> = e.iter().map(|x| (x.rotulo(), x.candidatos.len())).collect();
        assert_eq!(
            r,
            [("livre/dx12".to_owned(), 0), ("livre/vulkan".to_owned(), 5)]
        );
        // Lote por jogo (F7): os estratos `jogo` do Bevy.
        let l = por_nome(&["LOTE_3".into()], Simulador::Bevy).unwrap();
        let e = estratos(&l, &o_bevy().apis);
        let r: Vec<(String, usize)> = e.iter().map(|x| (x.rotulo(), x.candidatos.len())).collect();
        assert_eq!(
            r,
            [
                ("livre/dx12".to_owned(), 0),
                ("livre/vulkan".to_owned(), 0),
                ("jogo/dx12".to_owned(), 2),
                ("jogo/vulkan".to_owned(), 2),
            ]
        );
        // Lote do Windows: global, cenário `livre`.
        let l = por_nome(&["lote-w1".into()], Simulador::NvtSim).unwrap();
        assert_eq!(l, ["win32ps-16", "win32ps-28"]);
        assert!(por_nome(&["lote-99".into()], Simulador::Bevy).is_err());
    }

    #[test]
    fn so_regressao_tem_so_as_bases_livres() {
        let e = estratos(&[], &o().apis);
        assert_eq!(e.len(), 3);
        assert!(e.iter().all(|x| x.candidatos.is_empty()));
    }

    #[test]
    fn estimativa_bem_abaixo_das_duas_horas() {
        let lista = padrao(Simulador::NvtSim, false, &vazio(), &vazio());
        let (_, pior, tipico) = estimativa(&estratos(&lista, &o().apis), &o());
        assert!(tipico < 30.0, "típico {tipico:.1} min");
        assert!(pior < 75.0, "pior caso {pior:.1} min");
    }

    #[test]
    fn estimativa_bevy_dentro_do_limite() {
        let lista = padrao(Simulador::Bevy, false, &vazio(), &vazio());
        let (_, pior, tipico) = estimativa(&estratos(&lista, &o_bevy().apis), &o_bevy());
        assert!(tipico < 30.0, "típico {tipico:.1} min");
        assert!(pior < 90.0, "pior caso {pior:.1} min");
    }

    #[test]
    fn decididos_saem_do_padrao_menos_rejulgamentos() {
        let mut d = BTreeMap::new();
        for n in ["prioridade-alta-jogo", "sem-sync"] {
            d.insert(
                n.to_owned(),
                Decidido {
                    decisao: Decisao::SemEfeito,
                    execucao: "x".into(),
                    cena: CENA.into(),
                    cenas: Vec::new(),
                    rodada: None,
                    sem_piora: None,
                },
            );
        }
        let p = padrao(Simulador::NvtSim, false, &d, &vazio());
        assert!(!p.contains(&"prioridade-alta-jogo"));
        assert!(p.contains(&"sem-sync"));
        // Cena antiga não conta.
        d.get_mut("prioridade-alta-jogo").unwrap().cena = "nvt-sim 2".into();
        assert!(padrao(Simulador::NvtSim, false, &d, &vazio()).contains(&"prioridade-alta-jogo"));
    }

    #[test]
    fn decisoes_por_simulador() {
        let decidido = |cena: &str, cenas: Vec<String>| Decidido {
            decisao: Decisao::Descartar,
            execucao: "x".into(),
            cena: cena.into(),
            cenas,
            rodada: None,
            sem_piora: None,
        };
        let c = "platform-boost-jogo";
        let mut bevy = vazio();
        bevy.insert(c.into(), decidido(crate::sim::CENA_BEVY, Vec::new()));
        // O decidido no Bevy sai do padrão do Bevy, não do nvt-sim.
        assert!(!padrao(Simulador::Bevy, false, &bevy, &vazio()).contains(&c));
        assert!(padrao(Simulador::NvtSim, false, &bevy, &vazio()).contains(&c));
        let mut sim = vazio();
        sim.insert(c.into(), decidido(CENA, Vec::new()));
        assert!(!padrao(Simulador::NvtSim, false, &sim, &vazio()).contains(&c));
        assert!(padrao(Simulador::Bevy, false, &sim, &vazio()).contains(&c));
        // A decisão conjunta sai dos dois.
        let mut conj = vazio();
        conj.insert(
            c.into(),
            decidido("", vec![CENA.to_owned(), crate::sim::CENA_BEVY.to_owned()]),
        );
        assert!(!padrao(Simulador::Bevy, false, &vazio(), &conj).contains(&c));
        assert!(!padrao(Simulador::NvtSim, false, &vazio(), &conj).contains(&c));
        assert_ne!(Simulador::Bevy.arquivo_decisoes(), DECISOES_CONJUNTAS);
        assert_ne!(Simulador::NvtSim.arquivo_decisoes(), DECISOES_CONJUNTAS);
    }

    #[test]
    fn opcoes_com_sim() {
        let b = opcoes(&args("--sim bevy --semente 1")).unwrap();
        assert_eq!(b.sim, Simulador::Bevy);
        assert_eq!(b.apis, ["dx12", "vulkan"]);
        assert_eq!(b.latencia(), crate::sim::LATENCIA_BEVY);
        assert_eq!(b.cena(), crate::sim::CENA_BEVY);
        assert!(opcoes(&args("--sim bevy --apis dx11")).is_err());
        assert!(opcoes(&args("--latencia 1")).is_err());
        assert!(opcoes(&args("--pipeline")).is_err());
        assert!(opcoes(&args("--sim xyz")).is_err());
        assert!(opcoes(&args("--sim")).is_err());
        assert!(opcoes(&args("--sim bevy --latencia 3")).is_err());
        let b1 = opcoes(&args("--sim bevy --latencia 1 --pipeline --semente 1")).unwrap();
        assert_eq!((b1.latencia(), b1.pipeline()), (1, true));
        assert_ne!(b1.cena(), crate::sim::CENA_BEVY);
        // Sem --sim: como antes.
        let n = opcoes(&args("--semente 7")).unwrap();
        assert_eq!(n, o());
        assert_eq!(n.cena(), CENA);
        let c = opcoes(&args("--sim bevy --controle --sem-corte --semente 1")).unwrap();
        assert!(c.controle && c.sem_corte);
        assert_eq!(c.base_de, None);
        assert!(!c.sem_limitrofe);
        let s = opcoes(&args("--sim bevy --sem-limitrofe --semente 1")).unwrap();
        assert!(s.sem_limitrofe && !s.sem_corte);
        let r = opcoes(&args("--sim bevy --base-de 3eb74b8 --semente 1")).unwrap();
        assert_eq!(r.base_de.as_deref(), Some("3eb74b8"));
        assert!(opcoes(&args("--base-de")).is_err());
        assert!(opcoes(&args("--base-de --sim bevy")).is_err());
    }

    #[test]
    fn compostos_so_com_base_de() {
        let lista = ["ciclo-final", "sem-sync"];
        assert!(conferir_compostos(&lista, &o_bevy()).is_err());
        let com = Opcoes {
            base_de: Some("3eb74b8".into()),
            ..o_bevy()
        };
        assert!(conferir_compostos(&lista, &com).is_ok());
        assert!(conferir_compostos(&["sem-sync"], &o_bevy()).is_ok());
        // Estratos: ciclo-final no `livre`, ciclo-final-jogo no `jogo`.
        let e = estratos(&["ciclo-final", "ciclo-final-jogo"], &com.apis);
        let por: Vec<(String, Vec<&str>)> = e
            .iter()
            .map(|x| (x.rotulo(), x.candidatos.clone()))
            .collect();
        assert_eq!(
            por,
            [
                ("livre/dx12".to_owned(), vec!["ciclo-final"]),
                ("livre/vulkan".to_owned(), vec!["ciclo-final"]),
                ("jogo/dx12".to_owned(), vec!["ciclo-final-jogo"]),
                ("jogo/vulkan".to_owned(), vec!["ciclo-final-jogo"]),
            ]
        );
        // Pelo nome, no Bevy e no nvt-sim.
        assert!(por_nome(&["ciclo-final-jogo".into()], Simulador::Bevy).is_ok());
        assert!(por_nome(&["ciclo-final".into()], Simulador::NvtSim).is_ok());
    }

    fn sessao_com(osc: f64) -> Sessao {
        Sessao {
            rotulo: "x".into(),
            frames: 1000,
            oscilacao: osc,
            fps_medio: 200.0,
            low_1: 100.0,
            ft_p99: 5.0,
            tela_media: Some(8.0),
            tela_p99: Some(16.0),
            entrada_tela_media: None,
            entrada_tela_p99: None,
            entrada_media: None,
            entrada_p99: None,
            inicio_ms: None,
            modo: String::new(),
        }
    }

    #[test]
    fn corte_mantem_quem_ainda_pode() {
        let base = vec![sessao_com(10.0), sessao_com(10.1)];
        assert!(ainda_pode_mudar(
            &base,
            &[sessao_com(8.0), sessao_com(8.1)],
            &[]
        ));
        // Sobreposto em tudo: sai.
        assert!(!ainda_pode_mudar(
            &base,
            &[sessao_com(10.05), sessao_com(9.0)],
            &[]
        ));
    }

    #[test]
    fn corte_reconhece_piora() {
        let base = vec![sessao_com(10.0), sessao_com(10.1)];
        // Pior em todos os pares: ainda pode chegar a piora em 4 contra 4.
        assert!(ainda_pode_mudar(
            &base,
            &[sessao_com(12.0), sessao_com(12.1)],
            &[]
        ));
        // Equilibrado: cortado.
        assert!(!ainda_pode_mudar(
            &base,
            &[sessao_com(10.05), sessao_com(9.95)],
            &[]
        ));
        // Melhor em todos: continua.
        assert!(ainda_pode_mudar(
            &base,
            &[sessao_com(8.0), sessao_com(8.1)],
            &[]
        ));
        // Diferença só num grupo mascarado: cortado.
        let lat = |t: f64| Sessao {
            tela_media: Some(t),
            tela_p99: Some(t * 2.0),
            ..sessao_com(10.0)
        };
        let b = vec![lat(8.0), lat(8.1)];
        let pior = [lat(12.0), lat(12.1)];
        assert!(ainda_pode_mudar(&b, &pior, &[]));
        assert!(!ainda_pode_mudar(&b, &pior, &[Grupo::Latencia]));
        // Sem sessões válidas suficientes para julgar: fica.
        assert!(ainda_pode_mudar(&base, &[sessao_com(10.05)], &[]));
    }

    #[test]
    fn sem_corte_para_rejulgamento_controle_e_compostos() {
        for c in ["sem-sync", "sem-baixa-latencia", "sem-energia-por-jogo"] {
            assert!(isento_do_corte(c, false, false), "{c}");
        }
        for c in candidatos::COMPOSTOS {
            assert!(isento_do_corte(c, false, false), "{c}");
        }
        assert!(!isento_do_corte("platform-boost-jogo", false, false));
        assert!(isento_do_corte("platform-boost-jogo", true, false));
        assert!(isento_do_corte("platform-boost-jogo", false, true));
    }

    fn meta(cena: &str, gpu: &str, hz: Option<u64>, sha: Option<&str>) -> Value {
        let mut m = json!({"cena": cena, "gpu": gpu});
        if let Some(h) = hz {
            m["tela"] = json!({"hz": h});
        }
        if let Some(s) = sha {
            m["regras"] = json!({"sha_settings": "s", "sha_base": s});
        }
        m
    }

    #[test]
    fn regressao_hz_ausente_compativel() {
        let atual = meta(CENA, "g", Some(240), Some("a"));
        assert!(comparavel(&atual, &meta(CENA, "g", None, Some("a"))));
        assert!(comparavel(&atual, &meta(CENA, "g", Some(240), Some("a"))));
        assert!(!comparavel(&atual, &meta(CENA, "g", Some(144), Some("a"))));
        assert!(!comparavel(&atual, &meta(CENA, "g", Some(240), Some("b"))));
        assert!(!comparavel(&atual, &meta(CENA, "g", Some(240), None)));
        assert!(!comparavel(
            &atual,
            &meta("outra", "g", Some(240), Some("a"))
        ));
        assert!(!comparavel(&atual, &meta(CENA, "h", Some(240), Some("a"))));
    }

    #[test]
    fn meta_completo() {
        let o = o_bevy();
        let ambiente = json!({
            "regras": {"origem": "arvore", "sha_settings": "s", "sha_base": "b", "commit": "c", "limpo": true},
            "capacidades": {"gpu": "x"},
            "tela": {"hz": 240, "hz_max": 240, "largura": 1920, "altura": 1080},
            "frametune": {"ligado": false},
        });
        let m = montar_meta(&EntradaMeta {
            commit: "abc".into(),
            driver: "621.40".into(),
            gpu: "GPU".into(),
            lista: &["sem-sync"],
            o: &o,
            ambiente,
        });
        assert_eq!(m["simulador"], "nvt-bevy");
        assert_eq!(m["cena"], crate::sim::CENA_BEVY);
        for k in ["origem", "sha_settings", "sha_base", "commit", "limpo"] {
            assert!(m["regras"].get(k).is_some(), "regras.{k}");
        }
        for k in ["capacidades", "tela", "frametune", "mascara", "criterio"] {
            assert!(!m[k].is_null(), "{k}");
        }
        assert_eq!(m["latencia"], crate::sim::LATENCIA_BEVY);
        assert_eq!(m["pipeline"], crate::sim::PIPELINE_BEVY);
        assert_eq!(hz_do_meta(&m), Some(240));
        assert_eq!(sha_regras(&m), Some(("s", "b")));
        assert_eq!(m["criterio"]["GANHO_MINIMO"], 2.0);
        assert_eq!(m["criterio"]["DANO_MINIMO"], 1.0);
        assert_eq!(m["criterio"]["MIN_SESSOES"], 4);
        assert_eq!(m["criterio"]["GANHO_MINIMO_LIMITROFE"], 0.01);
        assert_eq!(m["criterio"]["SESSOES_LIMITROFE"], 8);
        assert_eq!(m["sem_limitrofe"], false);
        assert!(m["base_de"].is_null());
        assert!(m.get("regras_compostos").is_none());
        // Com --base-de: a revisão e as regras dos compostos.
        let com = Opcoes {
            base_de: Some("3eb74b8".into()),
            ..o_bevy()
        };
        let m = montar_meta(&EntradaMeta {
            commit: "abc".into(),
            driver: "621.40".into(),
            gpu: "GPU".into(),
            lista: &["ciclo-final"],
            o: &com,
            ambiente: json!({
                "regras": {"origem": "3eb74b8", "sha_settings": "s", "sha_base": "a"},
                "regras_compostos": {"origem": "arvore", "sha_settings": "s", "sha_base": "b"},
            }),
        });
        assert_eq!(m["base_de"], "3eb74b8");
        assert_eq!(m["regras"]["origem"], "3eb74b8");
        assert_eq!(m["regras_compostos"]["origem"], "arvore");
        // Sem o ambiente, os campos existem e ficam nulos.
        let m = montar_meta(&EntradaMeta {
            commit: String::new(),
            driver: String::new(),
            gpu: String::new(),
            lista: &[],
            o: &self::o(),
            ambiente: json!({}),
        });
        for k in CAMPOS_AMBIENTE {
            assert!(m.get(k).is_some_and(Value::is_null), "{k}");
        }
        assert_eq!(m["simulador"], "nvt-sim");
        assert!(m["latencia"].is_null());
    }

    #[test]
    fn corte_mantem_limitrofe() {
        let base = vec![sessao_com(10.0), sessao_com(10.1)];
        // Todas as sessões na mesma direção, mas um par invertido: em 4
        // contra 4 não chega a p ≤ 1/70 nem a piora; fica pela rodada
        // limítrofe.
        let tendencia = [sessao_com(9.95), sessao_com(10.04)];
        assert!(!ainda_pode_mudar(&base, &tendencia, &[]));
        assert!(ainda_pode_limitrofe(&base, &tendencia, &[]));
        assert!(fica_no_corte(&base, &tendencia, &[]));
        // Sem a condição de direção: cortado.
        let sem = [sessao_com(9.95), sessao_com(10.06)];
        assert!(!ainda_pode_limitrofe(&base, &sem, &[]));
        assert!(!fica_no_corte(&base, &sem, &[]));
        // Com a condição só no grupo mascarado: cortado.
        let lat = |t: f64| Sessao {
            tela_media: Some(t),
            tela_p99: Some(t * 2.0),
            ..sessao_com(10.0)
        };
        let b = vec![lat(8.0), lat(8.1)];
        let c = [lat(7.95), lat(8.04)];
        assert!(fica_no_corte(&b, &c, &[]));
        assert!(!fica_no_corte(&b, &c, &[Grupo::Latencia]));
    }

    #[test]
    fn agenda_limitrofe() {
        let (e, f) = (Grupo::Estabilidade, Grupo::Fps);
        let mut d = Descoberta::new();
        d.insert(
            "livre/dx12".into(),
            vec![
                ("a", Efeito::Melhora(e)),
                ("b", Efeito::Limitrofe(f)),
                // Rejulgamento entra; composto, não.
                ("sem-sync", Efeito::Limitrofe(e)),
                ("ciclo-final", Efeito::Limitrofe(f)),
                ("c", Efeito::Neutro),
                ("p", Efeito::Piora(f)),
            ],
        );
        d.insert(
            "jogo/vulkan".into(),
            vec![("platform-boost-jogo", Efeito::Limitrofe(f))],
        );
        let a = agenda(&d, false, false);
        assert_eq!(
            a.confirmacao,
            BTreeMap::from([("livre/dx12".to_owned(), vec!["a"])])
        );
        assert_eq!(
            a.limitrofe,
            BTreeMap::from([
                ("jogo/vulkan".to_owned(), vec!["platform-boost-jogo"]),
                ("livre/dx12".to_owned(), vec!["b", "sem-sync"]),
            ])
        );
        // --controle: confirmação de todos e nenhuma rodada.
        let c = agenda(&d, true, false);
        assert!(c.limitrofe.is_empty());
        assert_eq!(c.confirmacao["livre/dx12"].len(), 6);
        // --sem-limitrofe: rodada vazia; a confirmação não muda.
        let s = agenda(&d, false, true);
        assert!(s.limitrofe.is_empty());
        assert_eq!(s.confirmacao, a.confirmacao);
    }

    #[test]
    fn pastas_da_rodada() {
        let exec =
            std::env::temp_dir().join(format!("nvt-medir-pastas-rodada-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&exec);
        let e = Estrato {
            cenario: Cenario::Livre,
            api: "dx12".into(),
            candidatos: Vec::new(),
        };
        let rodada = e.pasta(&exec).join(LIMITROFE);
        let conf = e.pasta(&exec).join(LIMITROFE_CONFIRMACAO);
        assert!(rodada.ends_with("livre/dx12/limitrofe"));
        assert!(conf.ends_with("livre/dx12/limitrofe-confirmacao"));
        for p in [&rodada, &conf, &exec.join("jogo/vulkan").join(LIMITROFE)] {
            std::fs::create_dir_all(p).unwrap();
        }
        let v: Vec<(String, String)> = relatorio::pastas_estratos(&exec)
            .into_iter()
            .map(|(c, a, _)| (c, a))
            .collect();
        let _ = std::fs::remove_dir_all(&exec);
        assert_eq!(
            v,
            [
                ("jogo".to_owned(), "vulkan".to_owned()),
                ("livre".to_owned(), "dx12".to_owned()),
            ]
        );
    }

    #[test]
    fn plano_com_limitrofe() {
        let o = o_bevy();
        // Elegível: 4 + 8 + 8 = 20 passadas; composto, --controle e
        // --sem-limitrofe: as 8 de hoje.
        assert_eq!(passadas_pior("platform-boost-jogo", &o), 20);
        assert_eq!(passadas_pior("sem-sync", &o), 20);
        assert_eq!(passadas_pior("ciclo-final", &o), 8);
        let controle = Opcoes {
            controle: true,
            ..o_bevy()
        };
        let sem = Opcoes {
            sem_limitrofe: true,
            ..o_bevy()
        };
        assert_eq!(passadas_pior("platform-boost-jogo", &controle), 8);
        assert_eq!(passadas_pior("platform-boost-jogo", &sem), 8);
        let lista = padrao(Simulador::Bevy, false, &vazio(), &vazio());
        let e = estratos(&lista, &o.apis);
        // Típico e pior de hoje: a mesma conta.
        let (sessoes, pior, tipico) = estimativa(&e, &o);
        let n: u32 = e.iter().map(|x| 1 + x.candidatos.len() as u32).sum();
        assert_eq!(sessoes, BLOCOS * 2 * n);
        let t = texto_plano(&o, &e);
        assert!(t.contains(&format!("até {sessoes} sessões")), "{t}");
        assert!(
            t.contains(&format!(
                "típico ~{tipico:.0} min, pior caso ~{pior:.0} min"
            )),
            "{t}"
        );
        let (k, s, _) = estimativa_limitrofe(&e, &o);
        assert!(k > 0 && s > sessoes, "{k} {s}");
        let linha = t
            .lines()
            .find(|l| l.starts_with("pior com rodada limítrofe"))
            .unwrap_or_else(|| panic!("{t}"));
        assert!(linha.contains(&format!("até {s} sessões")), "{linha}");
        assert!(
            linha.contains(&format!(
                "{k} candidatos elegíveis em 4 + 8 + 8 = 20 passadas, contra 8 no pior caso"
            )),
            "{linha}"
        );
        assert!(
            texto_plano(&sem, &e)
                .contains("pior com rodada limítrofe: igual ao pior caso (desligada")
        );
        assert!(
            texto_plano(&controle, &e)
                .contains("pior com rodada limítrofe: igual ao pior caso (--controle")
        );
    }

    #[test]
    fn limiares_inalterados() {
        assert_eq!(BLOCOS, 4);
        assert_eq!(CORTE, 2);
        assert_eq!(relatorio::GANHO_MINIMO, 2.0);
        assert_eq!(relatorio::DANO_MINIMO, 1.0);
        assert_eq!(relatorio::MIN_SESSOES, 4);
        assert_eq!(ALFA_DESCOBERTA, 1.0 / 70.0 + 1e-12);
        assert_eq!(ALFA_DANO, 1.0 / 20.0 + 1e-12);
        assert_eq!(ALFA_CONFIRMA, 1.0 / 20.0 + 1e-12);
        assert_eq!(SESSOES_LIMITROFE, 8);
    }
}

//! `nvt-medir auto`: mede candidatos sem ninguém, com o simulador `nvt-sim`
//! em Direct3D 11, Direct3D 12 e Vulkan.
//!
//! **Estratos.** Cada (cenário, API) é um estrato, com uma base e os
//! candidatos que valem nele.
//!
//! **Sessões curtas.** Cada sessão roda o simulador com aquecimento interno
//! e [`UTEIS_PADRAO`] s medidos, com as quatro fases em ciclos de
//! [`CICLO_PADRAO`] s. O PresentMon fica ligado a passada inteira e as
//! sessões são recortadas pelo QPC do simulador, sem margens.
//!
//! **Passadas.** A passada `p` roda um bloco de cada estrato; a ordem dentro
//! do bloco é sorteada (semente no `meta.json`) e invertida na passada
//! seguinte, o que cancela deriva lenta do PC (clocks, temperatura).
//! - Passadas 1–2: base e todos os candidatos.
//! - Corte: um candidato que em 2 contra 2 já não consegue chegar a p ≤ 1/70
//!   em 4 contra 4 em nenhuma métrica sai (as sessões que faltam não mudariam
//!   o veredito).
//! - Passadas 3–4: os que sobraram, e sempre a base do cenário `livre` (ela
//!   serve para a regressão).
//! - Passadas 5–8: confirmação, com sessões novas de base e candidato, só
//!   para quem melhorou.
//!
//! **Padrão.** Sem nomes, o `auto` mede os candidatos novos, os rejulgamentos
//! das regras atuais e a regressão. Os já decididos nesta cena ficam de fora
//! (`decisoes.json`); `--tudo` traz de volta os arquivados e os decididos.
//!
//! Cada execução fica em `local/medicao/execucoes/<AAAAMMDD-HHMMSS>/`, com
//! `<cenário>/<api>/` (CSV, quadros e resumo de cada sessão), `meta.json`,
//! `relatorio.txt` e `promocao.toml` (as regras que mudam).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::candidatos::{self, Cenario};
use crate::estatistica::{ALFA_DESCOBERTA, ainda_pode};
use crate::relatorio::{self, CONFIRMACAO, CORTADOS, Decisao, Efeito, Grupo, METRICAS, Sessao};
use crate::{APIS, PASTA, opcao, presentmon};

/// Versão da cena: execuções com cenas diferentes não se comparam.
pub const CENA: &str = "nvt-sim 3 (ciclo 6 s, 12 s úteis, QPC)";
/// Segundos medidos por sessão.
pub const UTEIS_PADRAO: u32 = 12;
/// Ciclo das quatro fases, em segundos.
pub const CICLO_PADRAO: u32 = 6;
/// Aquecimento dentro de cada sessão, fora da medição, em segundos.
pub const AQUECER_SESSAO: u32 = 2;
/// Aquecimento térmico no começo da execução, em segundos.
const AQUECER_EXECUCAO: u32 = 45;
/// Custo fixo estimado de uma sessão (abrir o processo e o dispositivo,
/// criar shaders, fechar, ligar e voltar o candidato), em segundos.
const CUSTO_SESSAO: f64 = 2.5;
/// Sessões por lado na descoberta e na confirmação.
const BLOCOS: u32 = 4;
/// Passada do corte (depois dela, 2 contra 2).
const CORTE: u32 = 2;
/// Classe de prioridade alta do Windows (`HIGH_PRIORITY_CLASS`).
const PRIORIDADE_ALTA: u32 = 0x80;

fn execucoes() -> PathBuf {
    Path::new(PASTA).join("execucoes")
}

/// `AAAAMMDD-HHMMSS` em UTC, sem dependências.
fn carimbo() -> String {
    let s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (dias, resto) = (s / 86_400, s % 86_400);
    // Conversão de dias desde 1970 para data civil (Howard Hinnant).
    let z = dias as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{a:04}{m:02}{d:02}-{:02}{:02}{:02}",
        resto / 3600,
        (resto / 60) % 60,
        resto % 60
    )
}

/// Gerador pseudoaleatório pequeno (xorshift64*), sem dependências.
struct Sorteio(u64);

impl Sorteio {
    fn novo(semente: u64) -> Self {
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

pub fn simulador() -> Result<PathBuf, String> {
    println!("compilando o simulador (release)…");
    let st = Command::new("cargo")
        .args(["build", "-q", "--release", "-p", "nvt-sim"])
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !st.success() {
        return Err("falha ao compilar o nvt-sim".into());
    }
    let p = PathBuf::from("target/release/nvt-sim.exe");
    p.exists()
        .then_some(p)
        .ok_or_else(|| "target/release/nvt-sim.exe não encontrado".into())
}

/// O FrameTune precisa estar ligado (a base é o FrameTune aplicado) e
/// fechado (ele regravaria o driver no meio da medição).
pub fn conferir_frametune() -> Result<(), String> {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let caminho = Path::new(&base).join("nv-tuner").join("nv-tuner.json");
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("estado do FrameTune ({}): {e}", caminho.display()))?;
    let ligado = serde_json::from_str::<serde_json::Value>(&texto)
        .ok()
        .and_then(|v| v.get("ligado")?.as_bool())
        .unwrap_or(false);
    if !ligado {
        return Err("o FrameTune está desligado: abra-o e clique em “Voltar a ajustar” (a base é o FrameTune aplicado)".into());
    }
    let aberto = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq nv-tuner.exe", "/NH"])
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("nv-tuner.exe")
        });
    if aberto {
        return Err("feche o FrameTune antes de medir: ele regravaria o driver no meio".into());
    }
    if std::env::var("USERNAME").is_ok_and(|u| u.ends_with('$') || u == "SYSTEM") {
        return Err("rode como o seu usuário (administrador), não como SYSTEM: os ajustes em HKCU iriam para outra conta".into());
    }
    Ok(())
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
        let filho = Command::new(presentmon()?)
            .args([
                "--session_name",
                SESSAO_ETW,
                "--stop_existing_session",
                "--process_name",
                candidatos::EXE_SIM,
                "--process_name",
                candidatos::EXE_JOGO,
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
        std::thread::sleep(std::time::Duration::from_millis(1500));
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

/// Opções do `auto`.
#[derive(Debug, Clone)]
pub struct Opcoes {
    pub uteis: u32,
    pub ciclo: u32,
    pub apis: Vec<String>,
    pub semente: u64,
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
fn ordem(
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
    let por_sessao = f64::from(o.uteis + AQUECER_SESSAO) + CUSTO_SESSAO;
    let aquecer = f64::from(AQUECER_EXECUCAO) + 12.0 * e.len().min(APIS.len()) as f64;
    let n: u32 = e.iter().map(|x| 1 + x.candidatos.len() as u32).sum();
    let cands: u32 = e.iter().map(|x| x.candidatos.len() as u32).sum();
    let livres = e.iter().filter(|x| x.cenario == Cenario::Livre).count() as u32;
    let pior = BLOCOS * n * 2;
    let tipico = CORTE * n + (BLOCOS - CORTE) * (livres + cands.div_ceil(3) * 2);
    let min = |s: u32| (f64::from(s) * por_sessao + aquecer) / 60.0;
    (pior, min(pior), min(tipico))
}

fn proximo(pasta: &Path, rotulo: &str) -> PathBuf {
    (1..)
        .map(|i| pasta.join(format!("{rotulo}-{i}.csv")))
        .find(|p| !p.with_extension("json").exists())
        .expect("sempre há um número livre")
}

/// Uma sessão do simulador. Grava `<sessão>.json` e `<sessão>.quadros`; o
/// CSV do PresentMon chega no fim da passada. Devolve o pid.
fn sessao(
    sim: &Path,
    c: Cenario,
    api: &str,
    arquivo: &Path,
    o: &Opcoes,
    aquecer: u32,
) -> Result<u32, String> {
    let exe = sim.with_file_name(c.exe());
    let saida = Command::new(&exe)
        .args(["--api", api, "--segundos", &o.uteis.to_string()])
        .args(["--ciclo", &o.ciclo.to_string()])
        .args(["--aquecer", &aquecer.to_string()])
        .arg("--quadros")
        .arg(arquivo.with_extension("quadros"))
        .args(c.args_sim())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    if !saida.status.success() {
        return Err(format!(
            "nvt-sim: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    let resumo = String::from_utf8_lossy(&saida.stdout).trim().to_owned();
    std::fs::write(arquivo.with_extension("json"), &resumo)
        .map_err(|e| format!("{}: {e}", arquivo.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&resumo).map_err(|e| format!("resumo do simulador: {e}"))?;
    if v.get("primeiro_plano")
        .and_then(serde_json::Value::as_f64)
        .is_some_and(|p| p < 0.9)
    {
        eprintln!("  aviso: o simulador perdeu o primeiro plano nesta sessão");
    }
    v.get("pid")
        .and_then(serde_json::Value::as_u64)
        .map(|p| p as u32)
        .ok_or_else(|| "resumo do simulador sem pid".into())
}

/// Liga o candidato (se não for a base), roda a sessão e volta, mesmo com
/// erro na sessão.
fn sessao_rotulo(
    sim: &Path,
    e: &Estrato,
    rotulo: &str,
    pasta: &Path,
    o: &Opcoes,
) -> Result<(u32, PathBuf), String> {
    let arquivo = proximo(pasta, rotulo);
    if rotulo == "base" {
        return sessao(sim, e.cenario, &e.api, &arquivo, o, AQUECER_SESSAO).map(|p| (p, arquivo));
    }
    candidatos::ligar(Path::new(PASTA), rotulo, false)?;
    let r = sessao(sim, e.cenario, &e.api, &arquivo, o, AQUECER_SESSAO);
    let v = candidatos::voltar_candidato(Path::new(PASTA)).map(|_| ());
    let pid = r?;
    v?;
    Ok((pid, arquivo))
}

/// Uma passada: um bloco de cada estrato, com o PresentMon ligado. `vivos`
/// diz quem roda; `subpasta` = `confirmacao` nas passadas de confirmação.
#[allow(clippy::too_many_arguments)]
fn passada(
    n: u32,
    total: u32,
    sim: &Path,
    execucao: &Path,
    estratos: &[Estrato],
    vivos: &BTreeMap<String, Vec<&'static str>>,
    subpasta: Option<&str>,
    o: &Opcoes,
    sorteio: &mut Sorteio,
    memoria: &mut BTreeMap<String, Vec<&'static str>>,
) -> Result<(), String> {
    let captura = Captura::iniciar(&execucao.join("pm").join(format!("passada-{n}")))?;
    let mut feitas: Vec<(u32, PathBuf)> = Vec::new();
    let mut erro = None;
    'estratos: for e in estratos {
        let Some(cands) = vivos.get(&e.rotulo()) else {
            continue;
        };
        let mut pasta = e.pasta(execucao);
        if let Some(s) = subpasta {
            pasta = pasta.join(s);
        }
        if let Err(x) = std::fs::create_dir_all(&pasta) {
            erro = Some(format!("{}: {x}", pasta.display()));
            break;
        }
        let rotulos: Vec<&'static str> = std::iter::once("base")
            .chain(cands.iter().copied())
            .collect();
        let chave = format!("{}/{}", e.rotulo(), subpasta.unwrap_or(""));
        for r in ordem(&chave, &rotulos, memoria, sorteio, n) {
            println!("passada {n}/{total} · {}: {r}", e.rotulo());
            match sessao_rotulo(sim, e, r, &pasta, o) {
                Ok(x) => feitas.push(x),
                Err(x) => {
                    erro = Some(x);
                    break 'estratos;
                }
            }
        }
    }
    let por_pid = captura.encerrar()?;
    for (pid, arquivo) in &feitas {
        match por_pid.get(pid) {
            Some(csv) => {
                std::fs::rename(csv, arquivo)
                    .or_else(|_| std::fs::copy(csv, arquivo).map(|_| ()))
                    .map_err(|e| format!("{}: {e}", arquivo.display()))?;
                match Sessao::de_arquivo(arquivo) {
                    Ok(s) => println!("  {}", s.linha()),
                    Err(e) => eprintln!("  {}: {e}", arquivo.display()),
                }
            }
            None => eprintln!(
                "  o PresentMon não gravou a sessão {} (pid {pid})",
                arquivo.display()
            ),
        }
    }
    match erro {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Valores de uma métrica nas sessões.
fn valores(s: &[Sessao], f: fn(&Sessao) -> Option<f64>) -> Vec<f64> {
    s.iter().filter_map(f).collect()
}

/// O candidato ainda pode melhorar alguma métrica com p ≤ 1/70 em 4 contra 4?
pub fn ainda_pode_melhorar(base: &[Sessao], cand: &[Sessao]) -> bool {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa)
        .any(|(_, f, maior, _)| {
            let (b, c) = (valores(base, *f), valores(cand, *f));
            !b.is_empty()
                && !c.is_empty()
                && ainda_pode(
                    &b,
                    &c,
                    BLOCOS as usize,
                    BLOCOS as usize,
                    *maior,
                    ALFA_DESCOBERTA,
                )
        })
}

/// Decisões anteriores (`local/medicao/decisoes.json`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Decidido {
    pub decisao: Decisao,
    pub execucao: String,
    pub cena: String,
}

fn arquivo_decisoes() -> PathBuf {
    Path::new(PASTA).join("decisoes.json")
}

fn ler_decisoes() -> BTreeMap<String, Decidido> {
    std::fs::read(arquivo_decisoes())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Candidatos padrão: sem os arquivados (a não ser com `tudo`) e sem os já
/// decididos nesta cena; rejulgamentos sempre entram.
pub fn padrao(tudo: bool, decididos: &BTreeMap<String, Decidido>) -> Vec<&'static str> {
    candidatos::nomes_auto(tudo)
        .into_iter()
        .filter(|n| {
            tudo || candidatos::rejulga(n).is_some()
                || !decididos.get(*n).is_some_and(|d| {
                    d.cena == CENA
                        && matches!(
                            d.decisao,
                            Decisao::Promover | Decisao::Descartar | Decisao::SemEfeito
                        )
                })
        })
        .collect()
}

fn meta(pasta: &Path, lista: &[&str], o: &Opcoes) -> serde_json::Value {
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    // Código com mudanças fora do commit: a execução não é reproduzível só
    // pelo hash.
    let sujo = Command::new("git")
        .args(["status", "--porcelain", "--", "crates", "regras"])
        .output()
        .is_ok_and(|o| !o.stdout.is_empty());
    let commit = if sujo {
        format!("{commit}+mudanças")
    } else {
        commit
    };
    let (driver, gpu) = match nvt_drs::NvApi::load() {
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
    };
    let m = serde_json::json!({
        "commit": commit,
        "driver": driver,
        "gpu": gpu,
        "candidatos": lista,
        "apis": o.apis,
        "uteis": o.uteis,
        "ciclo": o.ciclo,
        "semente": o.semente,
        "cena": CENA,
    });
    let _ = std::fs::write(
        pasta.join("meta.json"),
        serde_json::to_vec_pretty(&m).unwrap_or_default(),
    );
    m
}

fn ler_meta(pasta: &Path) -> Option<serde_json::Value> {
    std::fs::read(pasta.join("meta.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn opcoes(args: &[String]) -> Result<Opcoes, String> {
    let num = |n: &str, p: u32| -> Result<u32, String> {
        opcao(args, n).map_or(Ok(p), |v| {
            v.parse().map_err(|_| format!("{n} precisa ser um número"))
        })
    };
    let apis: Vec<String> = match opcao(args, "--apis") {
        Some(v) => v.split(',').map(|a| a.trim().to_owned()).collect(),
        None => APIS.iter().map(|a| a.to_string()).collect(),
    };
    if let Some(a) = apis.iter().find(|a| !APIS.contains(&a.as_str())) {
        return Err(format!("API desconhecida “{a}” (use {})", APIS.join(",")));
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
    Ok(Opcoes {
        uteis,
        ciclo: num("--ciclo", CICLO_PADRAO)?.max(1),
        apis,
        semente,
    })
}

fn tempo(inicio: Instant) -> String {
    let s = inicio.elapsed().as_secs();
    format!("{} min {:02} s", s / 60, s % 60)
}

pub fn rodar(args: &[String]) -> Result<(), String> {
    let o = opcoes(args)?;
    let tudo = args.iter().any(|a| a == "--tudo");
    let so_regressao = args.iter().any(|a| a == "--regressao");
    let pedidos: Vec<String> = args
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .cloned()
        .collect();
    let lista: Vec<&'static str> = if so_regressao {
        Vec::new()
    } else if pedidos.is_empty() || pedidos.iter().any(|p| p == "todos") {
        padrao(tudo, &ler_decisoes())
    } else {
        let mut v = Vec::new();
        for p in &pedidos {
            let c =
                candidatos::candidato(p).ok_or_else(|| format!("candidato desconhecido “{p}”"))?;
            v.push(c.nome);
        }
        v
    };
    let estratos = estratos(&lista, &o.apis);
    let (sessoes_max, min_max, min_tipico) = estimativa(&estratos, &o);

    if args.iter().any(|a| a == "--plano") {
        for e in &estratos {
            println!("{:<14} base + {}", e.rotulo(), e.candidatos.join(", "));
        }
        println!(
            "até {sessoes_max} sessões de {} s · típico ~{min_tipico:.0} min, pior caso ~{min_max:.0} min",
            o.uteis
        );
        return Ok(());
    }

    // Conferências antes de mexer em qualquer coisa.
    if let Some(c) = candidatos::estado(Path::new(PASTA))? {
        return Err(format!(
            "“{c}” ainda está ligado: rode `nvt-medir voltar` antes"
        ));
    }
    conferir_frametune()?;
    let sim = simulador()?;
    let inicio = Instant::now();

    let execucao = execucoes().join(carimbo());
    std::fs::create_dir_all(&execucao).map_err(|e| format!("{}: {e}", execucao.display()))?;
    meta(&execucao, &lista, &o);
    println!(
        "execução {} · {} estratos · típico ~{min_tipico:.0} min (pior caso ~{min_max:.0} min) · não use o PC até o fim",
        execucao.display(),
        estratos.len()
    );

    let usa_jogo = estratos.iter().any(|e| e.cenario == Cenario::Jogo);
    if usa_jogo {
        candidatos::preparar_jogo(Path::new(PASTA), &sim)?;
    }
    let r = medir(&sim, &execucao, &estratos, &o);
    let desfeito = if usa_jogo {
        candidatos::desfazer_preparo(Path::new(PASTA)).map(|_| ())
    } else {
        Ok(())
    };
    r?;
    desfeito?;

    // Relatório, regressão e decisões.
    let mut texto = relatorio::texto(&execucao)?;
    texto.push_str(&regressao_execucao(&execucao, &o.apis)?);
    let decisoes = relatorio::decisoes(&execucao)?;
    let nome_exec = execucao
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut decididos = ler_decisoes();
    for (c, d) in &decisoes {
        decididos.insert(
            c.clone(),
            Decidido {
                decisao: *d,
                execucao: nome_exec.clone(),
                cena: CENA.into(),
            },
        );
    }
    let _ = std::fs::write(
        arquivo_decisoes(),
        serde_json::to_vec_pretty(&decididos).unwrap_or_default(),
    );
    texto.push_str(&crate::promocao::gerar(&execucao, &decisoes)?);
    texto.push_str(&format!("\ntempo total: {}\n", tempo(inicio)));
    std::fs::write(execucao.join("relatorio.txt"), &texto)
        .map_err(|e| format!("relatorio.txt: {e}"))?;
    println!("\n{texto}");
    Ok(())
}

/// Aquecimento, passadas, corte e confirmação.
fn medir(sim: &Path, execucao: &Path, estratos: &[Estrato], o: &Opcoes) -> Result<(), String> {
    let mut sorteio = Sorteio::novo(o.semente);
    let mut memoria = BTreeMap::new();
    // Aquecimento: térmico uma vez e uma sessão curta por API (shaders e
    // pipelines), descartados.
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
        let tmp = execucao.join(format!("aquecimento-{}.csv", e.api));
        let curto = Opcoes {
            uteis: 1,
            ..o.clone()
        };
        sessao(sim, Cenario::Livre, &e.api, &tmp, &curto, aquecer)?;
        let _ = std::fs::remove_file(tmp.with_extension("json"));
        let _ = std::fs::remove_file(tmp.with_extension("quadros"));
    }

    let total = BLOCOS * 2;
    let mut vivos: BTreeMap<String, Vec<&'static str>> = estratos
        .iter()
        .map(|e| (e.rotulo(), e.candidatos.clone()))
        .collect();
    for n in 1..=BLOCOS {
        passada(
            n,
            total,
            sim,
            execucao,
            estratos,
            &vivos,
            None,
            o,
            &mut sorteio,
            &mut memoria,
        )?;
        if n == CORTE {
            let mut cortados = String::new();
            for e in estratos {
                let grupos = relatorio::sessoes(&e.pasta(execucao))?;
                let base = grupos.get("base").cloned().unwrap_or_default();
                let lista = vivos.get_mut(&e.rotulo()).expect("todo estrato tem lista");
                lista.retain(|c| {
                    let cand = grupos.get(*c).cloned().unwrap_or_default();
                    let fica = ainda_pode_melhorar(&base, &cand);
                    if !fica {
                        cortados.push_str(&format!("{}/{c}\n", e.rotulo()));
                        println!("corte · {}: {c} (sem chance de melhora)", e.rotulo());
                    }
                    fica
                });
            }
            let _ = std::fs::write(execucao.join(CORTADOS), cortados);
            // Estrato sem candidato vivo: só o `livre` continua (regressão).
            vivos.retain(|r, c| !c.is_empty() || r.starts_with("livre/"));
        }
    }

    // Confirmação: só quem melhorou na descoberta, com sessões novas.
    let mut conf: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
    for e in estratos {
        let grupos = relatorio::sessoes(&e.pasta(execucao))?;
        let Some(base) = grupos.get("base") else {
            continue;
        };
        for c in vivos.get(&e.rotulo()).into_iter().flatten() {
            if let Some(cand) = grupos.get(*c) {
                if matches!(relatorio::efeito(base, cand), Efeito::Melhora(_)) {
                    conf.entry(e.rotulo()).or_default().push(c);
                }
            }
        }
    }
    if conf.is_empty() {
        println!("nenhuma melhora na descoberta: sem confirmação.");
        return Ok(());
    }
    for n in 1..=BLOCOS {
        passada(
            BLOCOS + n,
            total,
            sim,
            execucao,
            estratos,
            &conf,
            Some(CONFIRMACAO),
            o,
            &mut sorteio,
            &mut memoria,
        )?;
    }
    Ok(())
}

/// Checagem rápida: uma sessão curta de cada candidato do padrão e da base
/// de cada estrato, para ver se cada modo do simulador e cada ajuste pegou
/// (junção com o PresentMon, modo de apresentação, prioridade do processo,
/// recursos de jogo do Windows).
pub fn checar(args: &[String]) -> Result<(), String> {
    let mut o = opcoes(args)?;
    if opcao(args, "--uteis").is_none() {
        o.uteis = 4;
    }
    let lista = padrao(false, &BTreeMap::new());
    let estratos = estratos(&lista, &o.apis);
    if let Some(c) = candidatos::estado(Path::new(PASTA))? {
        return Err(format!(
            "“{c}” ainda está ligado: rode `nvt-medir voltar` antes"
        ));
    }
    conferir_frametune()?;
    let sim = simulador()?;
    let execucao = execucoes().join(format!("checagem-{}", carimbo()));
    std::fs::create_dir_all(&execucao).map_err(|e| e.to_string())?;
    let usa_jogo = estratos.iter().any(|e| e.cenario == Cenario::Jogo);
    if usa_jogo {
        candidatos::preparar_jogo(Path::new(PASTA), &sim)?;
    }
    let vivos: BTreeMap<String, Vec<&'static str>> = estratos
        .iter()
        .map(|e| (e.rotulo(), e.candidatos.clone()))
        .collect();
    let r = passada(
        1,
        1,
        &sim,
        &execucao,
        &estratos,
        &vivos,
        None,
        &o,
        &mut Sorteio::novo(o.semente),
        &mut BTreeMap::new(),
    );
    if usa_jogo {
        candidatos::desfazer_preparo(Path::new(PASTA))?;
    }
    r?;
    let mut t = String::new();
    for e in &estratos {
        let pasta = e.pasta(&execucao);
        let mut arquivos: Vec<PathBuf> = std::fs::read_dir(&pasta)
            .map_err(|x| x.to_string())?
            .filter_map(|x| x.ok().map(|x| x.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        arquivos.sort();
        for j in arquivos {
            let resumo: serde_json::Value = std::fs::read(&j)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let csv = j.with_extension("csv");
            let sessao = Sessao::de_arquivo(&csv);
            t.push_str(&format!(
                "{:<14} {:<32} exe {} · prioridade 0x{:X}{} · recursos de jogo {} · {}\n",
                e.rotulo(),
                j.file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                resumo.get("exe").and_then(|v| v.as_str()).unwrap_or("?"),
                resumo
                    .get("prioridade")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                if resumo.get("prioridade").and_then(|v| v.as_u64())
                    == Some(u64::from(PRIORIDADE_ALTA))
                {
                    " (alta)"
                } else {
                    ""
                },
                resumo
                    .get("recursos_jogo")
                    .map_or("?".into(), |v| v.to_string()),
                match sessao {
                    Ok(s) => format!(
                        "modo {} · {} frames · entrada→tela {:.2} ms",
                        s.modo,
                        s.frames,
                        s.entrada_tela_media.unwrap_or(f64::NAN)
                    ),
                    Err(x) => format!("ERRO: {x}"),
                }
            ));
        }
    }
    std::fs::write(execucao.join("relatorio.txt"), &t).map_err(|e| e.to_string())?;
    println!("\n{t}");
    Ok(())
}

/// Calibração: `n` bases curtas por API, e a variação entre elas.
pub fn calibrar(args: &[String]) -> Result<(), String> {
    let o = opcoes(args)?;
    let n: u32 = opcao(args, "--sessoes").map_or(Ok(8), |v| {
        v.parse().map_err(|_| "--sessoes precisa ser um número")
    })?;
    conferir_frametune()?;
    let sim = simulador()?;
    let execucao = execucoes().join(format!("calibracao-{}", carimbo()));
    let mut sorteio = Sorteio::novo(o.semente);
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
    let mut memoria = BTreeMap::new();
    for e in &estratos {
        let tmp = execucao.join(format!("aquecimento-{}.csv", e.api));
        std::fs::create_dir_all(&execucao).map_err(|e| e.to_string())?;
        sessao(
            &sim,
            Cenario::Livre,
            &e.api,
            &tmp,
            &Opcoes {
                uteis: 1,
                ..o.clone()
            },
            20,
        )?;
    }
    for p in 1..=n {
        passada(
            p,
            n,
            &sim,
            &execucao,
            &estratos,
            &vivos,
            None,
            &o,
            &mut sorteio,
            &mut memoria,
        )?;
    }
    let mut t = format!("calibração: {n} bases de {} s por API\n", o.uteis);
    for e in &estratos {
        let base = relatorio::sessoes(&e.pasta(&execucao))?
            .remove("base")
            .unwrap_or_default();
        t.push_str(&format!("{}:\n", e.api));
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
    println!("{t}");
    Ok(())
}

/// Base do cenário `livre` em cada API contra as execuções anteriores com a
/// mesma cena e a mesma GPU.
fn regressao_execucao(execucao: &Path, apis: &[String]) -> Result<String, String> {
    let meta_atual = ler_meta(execucao).unwrap_or_default();
    let mesma = |m: &serde_json::Value| {
        m.get("cena") == meta_atual.get("cena") && m.get("gpu") == meta_atual.get("gpu")
    };
    let mut anteriores: Vec<PathBuf> = std::fs::read_dir(execucoes())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_dir()
                && p.as_path() < execucao
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.chars().next().is_some_and(|c| c.is_ascii_digit()))
                && ler_meta(p).is_some_and(|m| mesma(&m))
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
                "\n{api}: primeira execução desta cena nesta GPU, sem histórico para comparar.\n"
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
            uteis: UTEIS_PADRAO,
            ciclo: CICLO_PADRAO,
            apis: APIS.iter().map(|a| a.to_string()).collect(),
            semente: 7,
        }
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
        let lista = padrao(false, &BTreeMap::new());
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
            ["prioridade-alta-jogo", "sem-energia-por-jogo"]
        );
        // Pedido pelo nome, o cenário legado aparece.
        let e = estratos(&["owg-on"], &o().apis);
        assert!(e.iter().any(|x| x.rotulo() == "legado/dx11"));
    }

    #[test]
    fn so_regressao_tem_so_as_bases_livres() {
        let e = estratos(&[], &o().apis);
        assert_eq!(e.len(), 3);
        assert!(e.iter().all(|x| x.candidatos.is_empty()));
    }

    #[test]
    fn estimativa_bem_abaixo_das_duas_horas() {
        let lista = padrao(false, &BTreeMap::new());
        let (_, pior, tipico) = estimativa(&estratos(&lista, &o().apis), &o());
        assert!(tipico < 30.0, "típico {tipico:.1} min");
        assert!(pior < 75.0, "pior caso {pior:.1} min");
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
                },
            );
        }
        let p = padrao(false, &d);
        assert!(!p.contains(&"prioridade-alta-jogo"));
        assert!(p.contains(&"sem-sync"));
        // Cena antiga não conta.
        d.get_mut("prioridade-alta-jogo").unwrap().cena = "nvt-sim 2".into();
        assert!(padrao(false, &d).contains(&"prioridade-alta-jogo"));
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
        assert!(ainda_pode_melhorar(
            &base,
            &[sessao_com(8.0), sessao_com(8.1)]
        ));
        // Sobreposto em tudo: sai.
        assert!(!ainda_pode_melhorar(
            &base,
            &[sessao_com(10.05), sessao_com(9.0)]
        ));
    }
}

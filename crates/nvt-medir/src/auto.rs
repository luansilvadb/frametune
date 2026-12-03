//! `nvt-medir auto`: mede candidatos sem ninguém, com o simulador `nvt-sim`
//! em Direct3D 11, Direct3D 12 e Vulkan.
//!
//! Uma sessão de aquecimento por API (descartada) e depois `rodadas` rodadas;
//! em cada rodada, para cada API: uma base e uma sessão de cada candidato que
//! vale nela. O candidato volta ao original depois de cada sessão, e também
//! se algo der errado no meio.
//!
//! Cada execução fica em `local/medicao/execucoes/<AAAAMMDD-HHMMSS>/`, com uma
//! subpasta por API (CSVs e o resumo do simulador de cada sessão),
//! `meta.json` e `relatorio.txt`. No fim, a base de cada API é comparada com a
//! da execução anterior que tem a mesma API: uma métrica pior com faixas
//! separadas é marcada como **regressão**.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{APIS, PASTA, candidatos, opcao, presentmon, relatorio};

const PROCESSO_SIM: &str = "nvt-sim.exe";
/// Segundos ignorados no começo e no fim de cada sessão.
const MARGEM: u32 = 3;
/// Versão da cena: execuções com cenas diferentes não se comparam.
const CENA: &str = "nvt-sim 2 (4 fases, dx11/dx12/vulkan)";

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

fn simulador() -> Result<PathBuf, String> {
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

/// O FrameTune precisa estar ligado: a base é o FrameTune aplicado.
fn conferir_nv_tuner() -> Result<(), String> {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let caminho = Path::new(&base).join("nv-tuner").join("nv-tuner.json");
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("estado do FrameTune ({}): {e}", caminho.display()))?;
    let ligado = serde_json::from_str::<serde_json::Value>(&texto)
        .ok()
        .and_then(|v| v.get("ligado")?.as_bool())
        .unwrap_or(false);
    if ligado {
        Ok(())
    } else {
        Err("o FrameTune está desligado: abra-o e clique em “Voltar a ajustar” (a base é o FrameTune aplicado)".into())
    }
}

/// Uma sessão: PresentMon esperando o processo e o simulador rodando.
fn sessao(sim: &Path, api: &str, arquivo: &Path, segundos: u32) -> Result<(), String> {
    // O simulador sobe antes do PresentMon: com o PresentMon esperando um
    // processo que ainda não existe, a entrada não é atribuída a ele.
    let sim = Command::new(sim)
        .args(["--api", api, "--segundos", &segundos.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("nvt-sim: {e}"))?;
    let pm = Command::new(presentmon()?)
        .args(["--process_name", PROCESSO_SIM, "--output_file"])
        .arg(arquivo)
        .args([
            "--delay",
            &MARGEM.to_string(),
            "--timed",
            &(segundos - 2 * MARGEM).to_string(),
            "--terminate_after_timed",
            "--stop_existing_session",
            "--no_console_stats",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("PresentMon: {e}"));
    let saida = sim.wait_with_output().map_err(|e| format!("nvt-sim: {e}"));
    let fim_pm = pm.and_then(|mut p| p.wait().map_err(|e| format!("PresentMon: {e}")));
    let saida = saida?;
    if !saida.status.success() {
        return Err(format!(
            "nvt-sim: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    fim_pm?;
    let resumo = String::from_utf8_lossy(&saida.stdout);
    let _ = std::fs::write(arquivo.with_extension("json"), resumo.trim());
    let s = relatorio::Sessao::de_arquivo(arquivo)?;
    println!("  {}", s.linha());
    Ok(())
}

/// Quanto girar a ordem da rodada `r` (de 1 a `rodadas`) com `n` sessões:
/// a base sai no início, no meio e no fim, espalhada pelas rodadas.
fn giro(r: u32, rodadas: u32, n: usize) -> usize {
    ((r - 1) as usize * n / rodadas.max(1) as usize) % n.max(1)
}

fn proximo(pasta: &Path, rotulo: &str) -> PathBuf {
    (1..)
        .map(|i| pasta.join(format!("{rotulo}-{i}.csv")))
        .find(|p| !p.exists())
        .expect("sempre há um número livre")
}

/// Liga o candidato, roda uma sessão e volta, mesmo com erro na sessão.
fn sessao_candidato(
    sim: &Path,
    api: &str,
    candidato: &str,
    arquivo: &Path,
    segundos: u32,
) -> Result<(), String> {
    candidatos::ligar(Path::new(PASTA), candidato, false)?;
    let r = sessao(sim, api, arquivo, segundos);
    let v = candidatos::voltar(Path::new(PASTA));
    r.and(v)
}

fn meta(pasta: &Path, candidatos: &[String], apis: &[String], rodadas: u32, segundos: u32) {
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
                .map(|v| format!("{v:?}"))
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
        "candidatos": candidatos,
        "apis": apis,
        "rodadas": rodadas,
        "segundos": segundos,
        "cena": CENA,
    });
    let _ = std::fs::write(
        pasta.join("meta.json"),
        serde_json::to_vec_pretty(&m).unwrap_or_default(),
    );
}

pub fn rodar(args: &[String]) -> Result<(), String> {
    let rodadas: u32 = opcao(args, "--rodadas")
        .map_or(Ok(3), |v| v.parse())
        .map_err(|_| "--rodadas precisa ser um número")?;
    let segundos: u32 = opcao(args, "--segundos")
        .map_or(Ok(60), |v| v.parse())
        .map_err(|_| "--segundos precisa ser um número")?;
    if segundos <= 2 * MARGEM + 5 {
        return Err(format!(
            "--segundos precisa ser maior que {}",
            2 * MARGEM + 5
        ));
    }
    let apis: Vec<String> = match opcao(args, "--apis") {
        Some(v) => v.split(',').map(|a| a.trim().to_owned()).collect(),
        None => APIS.iter().map(|a| a.to_string()).collect(),
    };
    if let Some(a) = apis.iter().find(|a| !APIS.contains(&a.as_str())) {
        return Err(format!("API desconhecida “{a}” (use {})", APIS.join(",")));
    }
    let pedidos: Vec<String> = args
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .cloned()
        .collect();
    let lista: Vec<String> = if pedidos.is_empty() || pedidos.iter().any(|p| p == "todos") {
        candidatos::nomes_auto()
            .into_iter()
            .map(String::from)
            .collect()
    } else {
        for p in &pedidos {
            if !candidatos::nomes().contains(&p.as_str()) {
                return Err(format!("candidato desconhecido “{p}”"));
            }
        }
        pedidos
    };
    let sessoes_por_rodada: usize = apis
        .iter()
        .map(|a| 1 + lista.iter().filter(|c| candidatos::vale_para(c, a)).count())
        .sum();

    // Conferências antes de mexer em qualquer coisa.
    if let Some(c) = candidatos::estado(Path::new(PASTA))? {
        return Err(format!(
            "“{c}” ainda está ligado: rode `nvt-medir voltar` antes"
        ));
    }
    conferir_nv_tuner()?;
    let sim = simulador()?;

    let pasta = execucoes().join(carimbo());
    for a in &apis {
        std::fs::create_dir_all(pasta.join(a)).map_err(|e| format!("{}: {e}", pasta.display()))?;
    }
    meta(&pasta, &lista, &apis, rodadas, segundos);
    let total = apis.len() as u32 + rodadas * sessoes_por_rodada as u32;
    println!(
        "execução {} · {} sessões de {segundos} s (~{} min) · não use o PC até o fim",
        pasta.display(),
        total,
        (total * (segundos + 5)).div_ceil(60)
    );

    // Aquecimento de cada API: shaders e clocks, descartado.
    for a in &apis {
        let aquecimento = pasta.join(a).join("aquecimento.tmp");
        println!("aquecimento {a}");
        sessao(&sim, a, &aquecimento, segundos)?;
        let _ = std::fs::remove_file(&aquecimento);
        let _ = std::fs::remove_file(aquecimento.with_extension("json"));
    }

    // Rodadas: em cada API, a base e cada candidato uma vez. A ordem gira a
    // cada rodada para que a base não rode sempre primeiro: deriva do PC ao
    // longo da rodada (clocks, temperatura, processos de fundo) vira ruído em
    // vez de vantagem para quem roda cedo.
    for r in 1..=rodadas {
        for a in &apis {
            let dir = pasta.join(a);
            let mut ordem: Vec<&str> = std::iter::once("base")
                .chain(
                    lista
                        .iter()
                        .filter(|c| candidatos::vale_para(c, a))
                        .map(String::as_str),
                )
                .collect();
            let g = giro(r, rodadas, ordem.len());
            ordem.rotate_left(g);
            for c in ordem {
                println!("rodada {r}/{rodadas} · {a}: {c}");
                if c == "base" {
                    sessao(&sim, a, &proximo(&dir, "base"), segundos)?;
                } else {
                    sessao_candidato(&sim, a, c, &proximo(&dir, c), segundos)?;
                }
            }
        }
    }

    let mut texto = relatorio::texto(&pasta)?;
    for a in &apis {
        texto.push_str(&regressao(&pasta, a)?);
    }
    std::fs::write(pasta.join("relatorio.txt"), &texto)
        .map_err(|e| format!("relatorio.txt: {e}"))?;
    println!("\n{texto}");
    Ok(())
}

/// Base desta execução numa API contra a da execução anterior com a mesma
/// API (e a mesma cena).
fn regressao(pasta: &Path, api: &str) -> Result<String, String> {
    let mut todas: Vec<PathBuf> = std::fs::read_dir(execucoes())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.as_path() < pasta && p.join(api).is_dir())
        .collect();
    todas.sort();
    let atual = relatorio::sessoes(&pasta.join(api))?
        .remove("base")
        .unwrap_or_default();
    for anterior in todas.iter().rev() {
        let Some(base_ant) = relatorio::sessoes(&anterior.join(api))?.remove("base") else {
            continue;
        };
        let nome = anterior
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (linhas, piorou) = relatorio::comparacao(&base_ant, &atual);
        let mut t = format!("\n{api}: base contra a execução anterior ({nome})\n");
        for l in linhas {
            t.push_str(&l);
            t.push('\n');
        }
        t.push_str(
            if base_ant.len().min(atual.len()) < relatorio::MIN_SESSOES {
                "sessões insuficientes para comparar (são 3 de cada, no mínimo).\n"
            } else if piorou {
                "REGRESSÃO: a base piorou desde a execução anterior.\n"
            } else {
                "sem regressão.\n"
            },
        );
        return Ok(t);
    }
    Ok(format!(
        "\n{api}: primeira execução desta cena, sem histórico para comparar.\n"
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn carimbo_tem_o_formato() {
        let c = carimbo();
        assert_eq!(c.len(), 15);
        assert_eq!(&c[8..9], "-");
        assert!(c.starts_with("20"));
    }

    #[test]
    fn giro_espalha_a_base() {
        // 12 sessões em 3 rodadas: a base em 1º, 9º e 5º lugar.
        let lugares: Vec<usize> = (1..=3)
            .map(|r| {
                let mut o: Vec<usize> = (0..12).collect();
                o.rotate_left(giro(r, 3, 12));
                o.iter().position(|&x| x == 0).unwrap()
            })
            .collect();
        assert_eq!(lugares, [0, 8, 4]);
        assert_eq!(giro(1, 1, 5), 0);
        assert_eq!(giro(2, 3, 1), 0);
    }
}

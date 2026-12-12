//! `nvt-medir`: kit de medição dos candidatos a regra (`regras/candidatos-atlas.md`
//! e `regras/candidatos-drs.md`).
//!
//! Só para desenvolvimento: não entra no MSI. Rode num terminal de
//! administrador (gravar no driver e no registro exige), de qualquer pasta;
//! `relatorio <pasta>`, `decidir` e `inventario`, da raiz do repositório.
//!
//! ```text
//! nvt-medir conferir [--sim X]       só lê: nome e valor atual de cada setting candidata
//!                                    e os apps do perfil de teste
//! nvt-medir ligar <candidato> [--sim X]
//!                                    grava o candidato (guarda o original antes)
//! nvt-medir voltar                   volta tudo ao original: candidato → regras → preparo,
//!                                    comparando com o snapshot de antes, e a campanha com reinício
//! nvt-medir estado                   candidato, regras e preparo do ambiente, campanha com
//!                                    reinício, exes de teste no DRS e o perfil de teste
//!                                    ("nada aplicado" se vazio)
//! nvt-medir ambiente plano|aplicar|ida-e-volta [--de <rev>] [--sim X]
//!                                    a base (regras do repositório): o plano (só lê), aplicar
//!                                    e deixar, ou aplicar e desfazer conferindo o snapshot
//! nvt-medir capturar [rotulo]        uma sessão com o PresentMon (rótulo padrão: o candidato ligado ou "base")
//! nvt-medir relatorio [pasta]        métricas por sessão e comparação com "base"
//! nvt-medir auto [candidatos|lote-N|todos] [--sim nvt-sim|bevy] [--tudo] [--regressao] [--plano]
//!                [--apis …] [--uteis 12] [--ciclo 6] [--semente N] [--sem-corte] [--controle]
//!                [--sem-limitrofe] [--latencia 1|2] [--pipeline] [--base-de <rev>]
//!                                    tudo sozinho com um simulador (veja `auto.rs`), com a rodada
//!                                    limítrofe 8×8 agendada sozinha; nunca grava em regras/
//! nvt-medir checar [candidatos|lote-N] [--sim X] [--latencia 1|2] [--pipeline] [--base-de <rev>]
//!                                    uma sessão curta de cada candidato: cada ajuste pegou? a trava passa?
//! nvt-medir calibrar [--sessoes 8] [--sim X] [--base-de <rev>]
//!                                    variação entre bases curtas, por API
//! nvt-medir reinicio plano [candidatos…] | iniciar <candidatos…> [--semente N] [--sozinho] | continuar
//!                                    candidatos que só valem depois de reiniciar o PC, um boot
//!                                    por vez (veja `reinicio.rs`); o kit só reinicia o PC com
//!                                    `--sozinho`
//! nvt-medir decidir <execução>:<apis> [<execução>:<apis> …] [--aplicar] [--validacao]
//!                                    decisão conjunta (veja `promocao.rs`), com a rodada limítrofe lida
//!                                    das subpastas da mesma execução; só ele grava em regras/
//! nvt-medir inventario --h <arq> --csn <arq> [--csn <arq>…] [--ref <arq>] [--saida <arq>]
//!                      [--fontes <arq>] [--pretriagem <arq>] [--usos <arq.csv>]
//!                                    inventário das settings do driver (fase E0, só lê o
//!                                    driver; veja `inventario.rs`) em regras/varredura-inspector.md;
//!                                    `--usos`: só os perfis que usam cada valor (evidência do F13)
//! ```
//!
//! `--sim` escolhe o simulador: `nvt-sim` (padrão; DX11, DX12 e Vulkan) ou
//! `bevy` (DX12 e Vulkan). A base de toda sessão são as regras do repositório
//! aplicadas pelo próprio kit (`ambiente.rs`), com o FrameTune instalado
//! desligado (Desfazer tudo) e fechado; `--base-de <rev>` usa as regras de
//! outra revisão (validação cumulativa, com os compostos `ciclo-final*`).
//! Tudo fica em `local/medicao/` (fora do git): os CSVs do PresentMon,
//! `originais.json` do candidato, `ambiente/` (originais das regras, snapshot
//! e preparo), as decisões (`decisoes.json`, `decisoes-bevy.json`,
//! `decisoes-conjuntas.json`) e `decisoes/<carimbo>/` do `decidir`.

mod ambiente;
mod auto;
mod candidatos;
mod estatistica;
mod inventario;
mod promocao;
mod quadros;
mod reinicio;
mod relatorio;
mod sim;
mod varredura;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub(crate) const PASTA: &str = "local/medicao";
/// APIs do simulador, na ordem das rodadas.
pub(crate) const APIS: [&str; 3] = ["dx11", "dx12", "vulkan"];
const PASTA_PRESENTMON: &str = "local/presentmon";
const PROCESSO_PADRAO: &str = "wardogsclient-win64-shipping.exe";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = ir_para_a_raiz(&args).and_then(|()| reinicio::conferir_sem_campanha(&args)) {
        eprintln!("erro: {e}");
        return ExitCode::FAILURE;
    }
    let r = match args.first().map(String::as_str) {
        Some("conferir") => simulador_pedido(&args[1..]).and_then(candidatos::conferir),
        Some("ligar") => match args.get(1).filter(|a| !a.starts_with("--")) {
            Some(c) => simulador_pedido(&args[2..])
                .and_then(|s| candidatos::ligar(Path::new(PASTA), c, true, s)),
            None => Err(format!(
                "falta o candidato: {}",
                candidatos::nomes().join(", ")
            )),
        },
        Some("voltar") => ambiente::voltar(),
        Some("estado") => ambiente::estado(),
        Some("ambiente") => ambiente::comando(&args[1..]),
        Some("capturar") => capturar(&args[1..]),
        Some("relatorio") => {
            relatorio::imprimir(Path::new(args.get(1).map_or(PASTA, String::as_str)))
        }
        Some("auto") => auto::rodar(&args[1..]),
        Some("checar") => auto::checar(&args[1..]),
        Some("calibrar") => auto::calibrar(&args[1..]),
        Some("reinicio") => reinicio::comando(&args[1..]),
        Some("decidir") => promocao::decidir(&args[1..]),
        Some("inventario") => inventario::comando(&args[1..]),
        _ => {
            eprintln!("{}", AJUDA);
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

/// O estado do kit (originais, campanha com reinício) fica em
/// `local/medicao/` do repositório: lido a partir de outra pasta, o `voltar`
/// diria que não há nada a voltar. Quem recebe caminhos fica onde está.
fn ir_para_a_raiz(args: &[String]) -> Result<(), String> {
    let recebe_caminho = match args.first().map(String::as_str) {
        Some("decidir" | "inventario") => true,
        Some("relatorio") => args.len() > 1,
        _ => false,
    };
    if recebe_caminho {
        return Ok(());
    }
    let raiz = nvt_ambiente::raiz_repositorio();
    std::env::set_current_dir(&raiz)
        .map_err(|e| format!("{} (onde o kit foi compilado): {e}", raiz.display()))
}

const AJUDA: &str = "uso: nvt-medir conferir [--sim X] | ligar <candidato> [--sim X] | voltar | estado | \
ambiente plano|aplicar|ida-e-volta [--de <rev>] [--sim X] | \n\
capturar [rotulo] [--segundos N] [--atraso N] [--processo exe] | relatorio [pasta] | \n\
auto [candidatos|lote-N|todos] [--sim nvt-sim|bevy] [--tudo] [--regressao] [--plano] [--apis …] [--uteis N] [--ciclo N] [--semente N] \
[--sem-corte] [--controle] [--sem-limitrofe] [--latencia 1|2] [--pipeline] [--base-de <rev>] | \n\
checar [candidatos|lote-N] [--sim X] [--base-de <rev>] | calibrar [--sessoes N] [--sim X] [--base-de <rev>] | \n\
reinicio plano [candidatos…] | iniciar <candidatos…> [--semente N] [--sozinho] | continuar | \n\
decidir <execução>:<apis> [<execução>:<apis> …] [--aplicar] [--validacao] | \n\
inventario --h <arq> --csn <arq> [--csn <arq> …] [--ref <arq>] [--saida <arq>] [--fontes <arq>] [--pretriagem <arq>] [--usos <arq.csv>]";

/// `--sim` de um comando (padrão: `nvt-sim`).
pub(crate) fn simulador_pedido(args: &[String]) -> Result<sim::Simulador, String> {
    match opcao(args, "--sim") {
        Some(v) => sim::Simulador::de_nome(&v),
        None if args.iter().any(|a| a == "--sim") => Err("--sim precisa de um valor".into()),
        None => Ok(sim::Simulador::NvtSim),
    }
}

pub(crate) fn opcao(args: &[String], nome: &str) -> Option<String> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1).cloned())
}

fn rotulo_valido(r: &str) -> bool {
    !r.is_empty()
        && r.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub(crate) fn presentmon() -> Result<PathBuf, String> {
    let mut achados: Vec<PathBuf> = std::fs::read_dir(PASTA_PRESENTMON)
        .map_err(|e| format!("{PASTA_PRESENTMON}: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("PresentMon-") && n.ends_with(".exe"))
        })
        .collect();
    achados.sort();
    achados
        .pop()
        .ok_or_else(|| format!("nenhum PresentMon-*.exe em {PASTA_PRESENTMON}"))
}

/// Uma sessão de captura. Rótulo padrão: o candidato ligado, ou `base`.
fn capturar(args: &[String]) -> Result<(), String> {
    let rotulo = match args.first().filter(|a| !a.starts_with("--")) {
        Some(r) => r.clone(),
        None => candidatos::estado(Path::new(PASTA))?.unwrap_or_else(|| "base".into()),
    };
    if !rotulo_valido(&rotulo) {
        return Err(format!("rótulo inválido “{rotulo}” (use a-z, 0-9 e -)"));
    }
    let segundos = opcao(args, "--segundos").unwrap_or_else(|| "60".into());
    let atraso = opcao(args, "--atraso").unwrap_or_else(|| "10".into());
    let processo = opcao(args, "--processo").unwrap_or_else(|| PROCESSO_PADRAO.into());
    for (n, v) in [("--segundos", &segundos), ("--atraso", &atraso)] {
        if v.parse::<u32>().is_err() {
            return Err(format!("{n} precisa ser um número inteiro"));
        }
    }
    std::fs::create_dir_all(PASTA).map_err(|e| format!("{PASTA}: {e}"))?;
    let arquivo = (1..)
        .map(|i| Path::new(PASTA).join(format!("{rotulo}-{i}.csv")))
        .find(|p| !p.exists())
        .expect("sempre há um número livre");
    println!(
        "sessão “{rotulo}” → {}\nvolte ao jogo: a captura começa em {atraso} s e dura {segundos} s",
        arquivo.display()
    );
    let st = Command::new(presentmon()?)
        .args(["--process_name", &processo, "--output_file"])
        .arg(&arquivo)
        .args([
            "--delay",
            &atraso,
            "--timed",
            &segundos,
            "--terminate_after_timed",
            "--stop_existing_session",
            "--no_console_stats",
        ])
        .status()
        .map_err(|e| format!("PresentMon: {e}"))?;
    if !st.success() {
        return Err(format!("PresentMon terminou com {st}"));
    }
    match relatorio::Sessao::de_arquivo(&arquivo) {
        Ok(s) => println!("{}", s.linha()),
        Err(e) => return Err(format!("{}: {e}", arquivo.display())),
    }
    Ok(())
}

//! Travas do registro: pedido IPC, subcomando, opção, launcher ou processo
//! vigiado sem entrada em `regras/funcionalidades.toml` (e entrada do que não
//! existe mais) quebra o CI. Regras e jogos: `testes.rs`. Pontos de escrita, rede
//! e execução: `nvt-core/tests/pontos.rs`. Telas: `nvt-ui/src/ui/travas.rs`.

use std::collections::BTreeSet;

use clap::CommandFactory;
use nvt_detect::{ANTICHEAT_SO_DURANTE_JOGO, Launcher};
use nvt_engine::Portao;
use nvt_ipc::Requisicao;

use crate::Cli;

#[path = "../../../nvt-core/tests/varredura/mod.rs"]
mod varredura;
use varredura::{chaves, falhar, producao};

const O_QUE_FAZER: &str = "O que fazer: descreva o que o app faz numa entrada de \
    regras/funcionalidades.toml, com a chave em `cobre`; se a chave é de algo que não existe \
    mais, tire-a. Ver CONTRIBUTING.md, \"Registro do que o app faz\".";

/// Uma lista só para os nomes e para o `match`: variante nova não compila até
/// entrar aqui, e entrar aqui exige a entrada no registro.
macro_rules! variantes {
    ($tipo:ident, $nome:ident: $($v:ident)+) => {
        fn $nome() -> BTreeSet<String> {
            fn _exaustivo(x: &$tipo) {
                match x {
                    $($tipo::$v { .. } => {})+
                }
            }
            [$(stringify!($v)),+].map(str::to_owned).into()
        }
    };
}

variantes!(Requisicao, requisicoes:
    ObterEstado VerificarAtualizacoes ObterEstadoAtualizacao ObterPlano AplicarAgora
    RestaurarOriginal DefinirPreferencias ListarHistorico TravarSetting DestravarSetting
    ReescanearJogos AgenteConsultar AgenteRelatar DefinirAceiteExperimental
    ReverterAjusteUsuario ReverterConfigJogo MarcarAtualizacaoVista AplicarRecomendadas
    ObterSaude MarcarInicioVisto ListarPartidas ObterPartida ApagarPartidas ObterMapa);

variantes!(Launcher, launchers:
    Steam Riot Epic Gog Ubisoft Ea BattleNet Xbox Generico);

/// `existe` × as chaves do registro com o prefixo que passam em `da_fonte`.
fn confrontar(prefixo: &str, existe: &BTreeSet<String>, da_fonte: impl Fn(&str) -> bool) {
    let registradas: BTreeSet<String> = chaves(prefixo)
        .into_iter()
        .filter(|c| da_fonte(c))
        .collect();
    let mut erros: Vec<String> = existe
        .difference(&registradas)
        .map(|c| format!("{prefixo}:{c} existe no código e não está no registro"))
        .collect();
    erros.extend(
        registradas
            .difference(existe)
            .map(|c| format!("{prefixo}:{c} está no registro e não existe no código")),
    );
    falhar(&erros, O_QUE_FAZER);
}

#[test]
fn toda_requisicao_do_ipc_esta_no_registro() {
    confrontar("ipc", &requisicoes(), |_| true);
}

#[test]
fn todo_launcher_esta_no_registro() {
    confrontar("launcher", &launchers(), |_| true);
}

/// Subcomandos e opções do nvt-service, como o próprio clap os conhece.
#[test]
fn todo_subcomando_e_opcao_do_servico_esta_no_registro() {
    let mut cli = Cli::command();
    cli.build();
    let opcoes = |c: &clap::Command, prefixo: &str| -> Vec<String> {
        c.get_arguments()
            .map(|a| match a.get_long() {
                Some(l) => format!("{prefixo}--{l}"),
                None => format!("{prefixo}{}", a.get_id()),
            })
            .collect()
    };
    let gerais: BTreeSet<String> = opcoes(&cli, "").into_iter().collect();
    let mut cmds = BTreeSet::new();
    let mut flags = gerais.clone();
    for c in cli.get_subcommands().filter(|c| c.get_name() != "help") {
        assert!(
            !c.get_subcommands().any(|s| s.get_name() != "help"),
            "{}: subcomando dentro de subcomando não é conferido; acrescente aqui",
            c.get_name()
        );
        cmds.insert(c.get_name().to_owned());
        // As gerais (`global`) e o `--help` se repetem em todo subcomando.
        flags.extend(
            opcoes(c, "")
                .into_iter()
                .filter(|o| !gerais.contains(o))
                .map(|o| format!("{}/{o}", c.get_name())),
        );
    }
    // Com `/`: de outros programas (nvt-agente, nvt-assinar, exemplos).
    confrontar("cmd", &cmds, |c| !c.contains('/'));
    confrontar("flag", &flags, |c| {
        c.split_once('/').is_none_or(|(a, _)| cmds.contains(a))
    });
}

/// Textos que `main.rs` compara com os argumentos e todo `--x` do programa.
fn argumentos(programa: &str) -> BTreeSet<String> {
    let dir = format!("crates/{programa}/src/");
    let mut achados = BTreeSet::new();
    for f in producao()
        .into_iter()
        .filter(|f| f.arquivo.starts_with(&dir))
    {
        for (antes, dentro, depois) in f.strings() {
            let (antes, depois) = (antes.trim_end(), depois.trim_start());
            let opcao = dentro
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
                && dentro.starts_with('-')
                && dentro.len() > 1;
            let comparado = f.arquivo == format!("{dir}main.rs")
                && (antes.ends_with("==") || depois.starts_with("=>") || antes.ends_with('|'));
            if opcao || comparado {
                achados.insert(dentro.to_owned());
            }
        }
    }
    assert!(!achados.is_empty(), "nenhum argumento em {dir}");
    achados
}

#[test]
fn todo_argumento_do_agente_e_da_interface_esta_no_registro() {
    for (programa, prefixo) in [("nvt-agente", "cmd"), ("nvt-ui", "flag")] {
        let existe = argumentos(programa)
            .into_iter()
            .map(|a| format!("{programa}/{a}"))
            .collect();
        confrontar(prefixo, &existe, |c| c.starts_with(&format!("{programa}/")));
    }
}

/// Executáveis citados por nome no código do agente, do serviço e da detecção.
fn executaveis_no_codigo() -> BTreeSet<String> {
    const DE: [&str; 6] = [
        "crates/nvt-agente/",
        "crates/nvt-detect/",
        "crates/nvt-engine/",
        "crates/nvt-manutencao/",
        "crates/nvt-service/",
        "crates/nvt-windows/",
    ];
    producao()
        .into_iter()
        .filter(|f| DE.iter().any(|d| f.arquivo.starts_with(d)))
        .flat_map(|f| {
            f.literais.into_iter().filter(|s| {
                s.to_lowercase().ends_with(".exe")
                    && s.chars().next().is_some_and(char::is_alphanumeric)
                    && !s.contains([' ', '{'])
            })
        })
        .collect()
}

/// Os jogos da base estão em `jogo:`; todo outro processo vigiado, pelo nome.
#[test]
fn todo_processo_vigiado_esta_no_registro() {
    let base = nvt_core::BaseJogos::embutida().unwrap();
    let dos_jogos: BTreeSet<String> = base
        .jogos()
        .iter()
        .flat_map(|j| &j.executaveis)
        .map(|e| e.to_lowercase())
        .collect();
    // O conjunto que o portão realmente usa, sem jogos detectados.
    let mut vigiados = Portao::do_sistema().vigiados(&base, &[]);
    assert!(
        ANTICHEAT_SO_DURANTE_JOGO
            .iter()
            .all(|a| { vigiados.iter().any(|v| v.eq_ignore_ascii_case(a)) })
    );
    vigiados.extend(
        base.config_jogo()
            .arquivos()
            .iter()
            .flat_map(|a| a.processos_fechados.clone()),
    );
    // O que o programa executa está em `executa:`.
    let executa = chaves("executa");
    vigiados.extend(
        executaveis_no_codigo()
            .into_iter()
            .filter(|e| !executa.contains(e)),
    );
    let mut existe: BTreeSet<String> = vigiados
        .into_iter()
        .filter(|p| !dos_jogos.contains(&p.to_lowercase()))
        .collect();
    // Grupos sem nome próprio: vêm dos dados (base, detecção) ou do Windows.
    for grupo in [
        "base-de-jogos",
        "jogos-detectados",
        "processos-fechados",
        "windows-installer",
    ] {
        existe.insert(grupo.into());
    }
    confrontar("processo", &existe, |_| true);
}

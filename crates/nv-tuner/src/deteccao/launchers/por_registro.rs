//! GOG, Ubisoft Connect, EA app e Battle.net (registro e chaves de desinstalação).

use std::path::PathBuf;

use super::{Contexto, ultimo_componente};
use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher, caminho_windows};
use crate::deteccao::registro::{self, EntradaDesinstalacao, Hive};

const SEM_PASTA: &str = "instalado, mas sem a pasta";

fn caminho(s: &str) -> PathBuf {
    caminho_windows(s.trim().trim_matches('"'))
}

/// GOG: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` (`gameName`, `path`, `exe`).
pub fn gog(lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    let base = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let mut out = Vec::new();
    for id in registro::subchaves(Hive::Hklm, base, lacunas) {
        let k = format!(r"{base}\{id}");
        let Some(pasta) = registro::texto(Hive::Hklm, &k, "path", lacunas) else {
            lacunas.anotar(k, SEM_PASTA);
            continue;
        };
        let pasta = caminho(&pasta);
        let nome =
            registro::texto(Hive::Hklm, &k, "gameName", lacunas).unwrap_or_else(|| id.clone());
        let mut j = DetectedGame::new(Launcher::Gog, nome, &pasta).with_app_id(id);
        j.exe_indicado = registro::texto(Hive::Hklm, &k, "exe", lacunas).map(|e| caminho(&e));
        out.push(j);
    }
    Ok(out)
}

/// Ubisoft Connect: `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>\InstallDir`.
pub fn ubisoft(lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    let base = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    let mut out = Vec::new();
    for id in registro::subchaves(Hive::Hklm, base, lacunas) {
        let k = format!(r"{base}\{id}");
        let Some(dir) = registro::texto(Hive::Hklm, &k, "InstallDir", lacunas) else {
            lacunas.anotar(k, SEM_PASTA);
            continue;
        };
        let pasta = caminho(&dir);
        out.push(
            DetectedGame::new(Launcher::Ubisoft, ultimo_componente(&pasta), pasta).with_app_id(id),
        );
    }
    Ok(out)
}

/// Nome de aplicativo de launcher (não é jogo): igualdade com o nome em minúsculas,
/// lista `nomes_launcher` de `data/launchers.toml`.
fn e_launcher(nome: &str) -> bool {
    super::dados::tabela()
        .nomes_launcher
        .contains(&nome.to_lowercase())
}

/// Classifica uma entrada de desinstalação como jogo da EA ou da Blizzard.
pub fn classificar_publisher(e: &EntradaDesinstalacao, lacunas: &Lacunas) -> Option<DetectedGame> {
    let nome = e.display_name.as_deref()?;
    if e_launcher(nome) {
        return None;
    }
    let publ = e.publisher.as_deref().unwrap_or("").to_lowercase();
    // Primeira regra `[[publisher]]` de `data/launchers.toml` cujo texto esteja contido.
    let launcher = super::dados::tabela()
        .publisher
        .iter()
        .find(|(p, _)| publ.contains(p.as_str()))
        .map(|(_, l)| *l)?;
    let Some(pasta) = e.install_location.as_deref() else {
        lacunas.anotar(nome, SEM_PASTA);
        return None;
    };
    Some(DetectedGame::new(launcher, nome, caminho(pasta)).with_app_id(e.chave.clone()))
}

/// EA app: `...\Electronic Arts\<jogo>\Install Dir` e `...\EA Games\<jogo>`, mais `Uninstall`.
pub fn ea(
    entradas: &[EntradaDesinstalacao],
    lacunas: &Lacunas,
) -> Result<Vec<DetectedGame>, String> {
    let mut out = ea_registro(lacunas);
    out.extend(
        entradas
            .iter()
            .filter_map(|e| classificar_publisher(e, lacunas))
            .filter(|j| j.launcher == Launcher::Ea),
    );
    Ok(out)
}

/// Parte do scanner da EA que lê só as chaves próprias do registro.
fn ea_registro(lacunas: &Lacunas) -> Vec<DetectedGame> {
    let mut out = Vec::new();
    for base in [
        r"SOFTWARE\WOW6432Node\Electronic Arts",
        r"SOFTWARE\WOW6432Node\EA Games",
        r"SOFTWARE\Electronic Arts",
    ] {
        for nome in registro::subchaves(Hive::Hklm, base, lacunas) {
            if e_launcher(&nome) || nome.eq_ignore_ascii_case("EA Desktop") {
                continue;
            }
            let k = format!(r"{base}\{nome}");
            let Some(dir) = registro::texto(Hive::Hklm, &k, "Install Dir", lacunas)
                .or_else(|| registro::texto(Hive::Hklm, &k, "InstallDir", lacunas))
            else {
                continue;
            };
            out.push(DetectedGame::new(Launcher::Ea, nome, caminho(&dir)));
        }
    }
    out
}

/// Jogos de `launcher` entre os já classificados por publisher, na ordem original.
fn do_launcher(classificados: &[DetectedGame], launcher: Launcher) -> Vec<DetectedGame> {
    classificados
        .iter()
        .filter(|j| j.launcher == launcher)
        .cloned()
        .collect()
}

/// EA app pelo contexto (a classificação por publisher é feita uma vez só).
pub(crate) fn ea_ctx(ctx: &Contexto) -> Result<Vec<DetectedGame>, String> {
    let mut out = ea_registro(&ctx.lacunas);
    out.extend(do_launcher(ctx.por_publisher(), Launcher::Ea));
    Ok(out)
}

/// Battle.net pelo contexto.
pub(crate) fn battlenet_ctx(ctx: &Contexto) -> Result<Vec<DetectedGame>, String> {
    Ok(do_launcher(ctx.por_publisher(), Launcher::BattleNet))
}

/// Battle.net: melhor esforço pelas entradas com `Publisher = Blizzard Entertainment`.
pub fn battlenet(
    entradas: &[EntradaDesinstalacao],
    lacunas: &Lacunas,
) -> Result<Vec<DetectedGame>, String> {
    Ok(entradas
        .iter()
        .filter_map(|e| classificar_publisher(e, lacunas))
        .filter(|j| j.launcher == Launcher::BattleNet)
        .collect())
}

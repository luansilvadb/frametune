//! Rede de segurança: chaves de desinstalação do Windows.
//!
//! Aceita entradas com padrão conhecido de launcher (`Steam App <id>`,
//! `Riot Game <produto>`) ou cuja pasta tenha marcadores de jogo.

use std::path::{Path, PathBuf};

use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher};
use crate::deteccao::registro::EntradaDesinstalacao;

/// Arquivos/pastas cuja presença indica uma instalação de jogo.
fn tem_marcador(pasta: &Path, profundidade: u32, lacunas: &Lacunas) -> bool {
    let Some(rd) = lacunas.ler(pasta.display(), std::fs::read_dir(pasta)) else {
        return false;
    };
    for e in rd.filter_map(|e| lacunas.ler(pasta.display(), e)) {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let marcador = matches!(
            n.as_str(),
            "unityplayer.dll" | "nvngx_dlss.dll" | "easyanticheat" | "battleye" | "d3d12core.dll"
        ) || (n.ends_with("-shipping.exe"))
            || (dir && n == "binaries" && e.path().join("Win64").is_dir());
        if marcador {
            return true;
        }
        if dir && profundidade > 0 && tem_marcador(&e.path(), profundidade - 1, lacunas) {
            return true;
        }
    }
    false
}

/// Pastas que nunca são instalação de jogo (Windows, raiz de unidade, Program Files).
pub fn pasta_de_sistema(pasta: &Path) -> bool {
    let s = pasta
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    let windows = std::env::var("SystemRoot")
        .unwrap_or_else(|_| r"C:\Windows".into())
        .to_lowercase();
    let raiz = s.len() <= 2;
    let program_files = s.ends_with(r":\program files") || s.ends_with(r":\program files (x86)");
    raiz || program_files || s == windows || s.starts_with(&format!("{windows}\\"))
}

/// Classifica uma entrada; `sonda` decide pela pasta.
pub fn classificar(
    e: &EntradaDesinstalacao,
    sonda: impl Fn(&Path) -> bool,
) -> Option<DetectedGame> {
    let pasta = PathBuf::from(
        e.install_location
            .as_deref()?
            .trim_matches('"')
            .replace('/', "\\"),
    );
    if pasta_de_sistema(&pasta) {
        return None;
    }
    let nome = e.display_name.clone().unwrap_or_else(|| e.chave.clone());
    if let Some(id) = e.chave.strip_prefix("Steam App ") {
        return Some(DetectedGame::new(Launcher::Steam, nome, pasta).with_app_id(id));
    }
    if let Some(id) = e.chave.strip_prefix("Riot Game ") {
        let base = id.split('.').next().unwrap_or(id);
        // O próprio cliente da Riot também aparece como "Riot Game Riot_Client.".
        if base.eq_ignore_ascii_case("riot_client") {
            return None;
        }
        return Some(
            DetectedGame::new(Launcher::Riot, super::riot::nome_produto(base), pasta)
                .with_app_id(id),
        );
    }
    let n = nome.to_lowercase();
    // Nomes que indicam software que não é jogo (substring), de `data/launchers.toml`.
    if super::dados::tabela()
        .nao_jogo
        .iter()
        .any(|x| n.contains(x.as_str()))
    {
        return None;
    }
    sonda(&pasta).then(|| DetectedGame::new(Launcher::Generico, nome, pasta))
}

pub fn varrer(
    entradas: &[EntradaDesinstalacao],
    lacunas: &Lacunas,
) -> Result<Vec<DetectedGame>, String> {
    let sonda = |p: &Path| lacunas.pasta_existe(p) && tem_marcador(p, 2, lacunas);
    Ok(entradas
        .iter()
        .filter_map(|e| classificar(e, sonda))
        .collect())
}

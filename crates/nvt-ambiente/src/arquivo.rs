//! Leitura e gravação dos arquivos JSON do ambiente.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Lê um JSON; ausente = `None`, ilegível = erro (o arquivo fica onde está).
pub(crate) fn ler<T: DeserializeOwned>(caminho: &Path) -> Result<Option<T>, String> {
    match fs::read(caminho) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| format!("{} ilegível: {e}", nome(caminho))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", nome(caminho))),
    }
}

/// Grava de forma atômica: arquivo temporário novo e troca pelo definitivo.
pub(crate) fn gravar<T: Serialize>(caminho: &Path, valor: &T) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(valor).map_err(|e| e.to_string())?;
    gravar_bytes(caminho, &json)
}

/// Como [`gravar`], com o conteúdo pronto.
pub(crate) fn gravar_bytes(caminho: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    }
    let tmp = caminho.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let feito = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, caminho)
    };
    feito().map_err(|e| format!("gravar {}: {e}", nome(caminho)))
}

/// Apaga o arquivo; ausente não é erro.
pub(crate) fn apagar(caminho: &Path) -> Result<(), String> {
    match fs::remove_file(caminho) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("apagar {}: {e}", nome(caminho)))
        }
        _ => Ok(()),
    }
}

fn nome(caminho: &Path) -> String {
    caminho.file_name().map_or_else(
        || caminho.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

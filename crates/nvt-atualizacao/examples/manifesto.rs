//! Grava o `atualizacao.json` ao lado do MSI; usado por `instalador/publicar.ps1`.
//!
//! Uso: `cargo run -p nvt-atualizacao --example manifesto -- <arq.msi> <X.Y.Z>`

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use nvt_atualizacao::{Versao, gerar_manifesto_json, ler_manifesto, nome_msi, sha256_hex};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let resultado = match args.as_slice() {
        [msi, versao] => gravar(Path::new(msi), versao),
        _ => Err("uso: manifesto <arq.msi> <X.Y.Z>".to_string()),
    };
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

fn gravar(msi: &Path, versao: &str) -> Result<(), String> {
    let versao: Versao = versao.parse().map_err(|e| format!("{versao}: {e}"))?;
    let nome = nome_msi(versao);
    if msi.file_name().and_then(|n| n.to_str()) != Some(nome.as_str()) {
        return Err(format!(
            "o MSI deve se chamar {nome} (recebido {})",
            msi.display()
        ));
    }
    let bytes = fs::read(msi).map_err(|e| format!("ler {}: {e}", msi.display()))?;
    let json = gerar_manifesto_json(versao, bytes.len() as u64, &sha256_hex(&bytes));
    // O mesmo leitor do app: o que ele recusaria não é gravado.
    ler_manifesto(json.as_bytes()).map_err(|e| e.to_string())?;
    let destino = msi.with_file_name("atualizacao.json");
    fs::write(&destino, json).map_err(|e| format!("gravar {}: {e}", destino.display()))?;
    println!("Manifesto: {}", destino.display());
    Ok(())
}

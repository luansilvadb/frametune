//! Dados das regras, lidos dos próprios TOML (o registro não os duplica): nome,
//! motivo, status e valores de cada uma, em qualquer PC, sem avaliar nada.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct Regra {
    pub id: String,
    pub nome: String,
    pub status: String,
    pub motivo: String,
    /// `ajuste = valor`, como no TOML.
    pub aplicar: Vec<String>,
    pub arquivo: &'static str,
}

#[derive(Deserialize)]
struct Arquivo {
    regra: Vec<RegraToml>,
}

#[derive(Deserialize)]
struct RegraToml {
    id: String,
    descricao: String,
    status: String,
    motivo: String,
    aplicar: toml::Table,
}

/// Todas as regras de `base.toml`, `windows.toml` e `jogos.toml`.
pub fn embutidas() -> Result<Vec<Regra>, String> {
    let mut regras = Vec::new();
    for (arquivo, texto) in [
        ("regras/base.toml", nvt_core::BASE_TOML),
        ("regras/windows.toml", nvt_core::usuario::WINDOWS_TOML),
        ("regras/jogos.toml", nvt_core::JOGOS_TOML),
    ] {
        let a: Arquivo =
            toml::from_str(texto).map_err(|e| format!("{arquivo} não pôde ser lido:\n{e}"))?;
        regras.extend(a.regra.into_iter().map(|r| {
            Regra {
                id: r.id,
                nome: r.descricao,
                status: r.status,
                motivo: r.motivo,
                aplicar: r
                    .aplicar
                    .iter()
                    .map(|(k, v)| format!("{k} = {v}"))
                    .collect(),
                arquivo,
            }
        }));
    }
    Ok(regras)
}

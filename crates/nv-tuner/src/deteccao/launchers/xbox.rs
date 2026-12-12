//! Xbox / Microsoft Store: `<unidade>:\XboxGames\<jogo>\Content\MicrosoftGame.config`.

use std::path::{Path, PathBuf};

use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher};

/// Campos relevantes de `MicrosoftGame.config`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ConfigXbox {
    pub nome: Option<String>,
    pub exe: Option<String>,
    pub identidade: Option<String>,
}

/// Valor de um atributo dentro da primeira tag `<tag ...>` encontrada.
fn atributo(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let abre = format!("<{tag}");
    let mut resto = xml;
    while let Some(i) = resto.find(&abre) {
        let depois = &resto[i + abre.len()..];
        // Garante que é a tag exata (não <ExecutableList> para <Executable>).
        if depois.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>') {
            let fim = depois.find('>').unwrap_or(depois.len());
            let corpo = &depois[..fim];
            let chave = format!("{attr}=");
            let mut pos = 0;
            while let Some(j) = corpo[pos..].find(&chave) {
                let ini = pos + j;
                let antes_ok = ini == 0 || corpo[..ini].ends_with(|c: char| c.is_whitespace());
                let v = &corpo[ini + chave.len()..];
                if antes_ok {
                    let aspas = v.chars().next()?;
                    if aspas == '"' || aspas == '\'' {
                        let v = &v[1..];
                        return v.find(aspas).map(|f| desescapar(&v[..f]));
                    }
                }
                pos = ini + chave.len();
            }
        }
        resto = depois;
    }
    None
}

fn desescapar(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn config(xml: &str) -> ConfigXbox {
    ConfigXbox {
        nome: atributo(xml, "ShellVisuals", "DefaultDisplayName")
            .filter(|s| !s.starts_with("ms-resource:")),
        exe: atributo(xml, "Executable", "Name"),
        identidade: atributo(xml, "Identity", "Name"),
    }
}

/// Varre uma pasta `XboxGames`.
pub fn varrer_dir(xbox_games: &Path, lacunas: &Lacunas) -> Vec<DetectedGame> {
    let Some(rd) = lacunas.ler(xbox_games.display(), std::fs::read_dir(xbox_games)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.filter_map(|e| lacunas.ler(xbox_games.display(), e)) {
        let base = e.path();
        if !lacunas.pasta_existe(&base) {
            continue;
        }
        out.push(DetectedGame::new(
            Launcher::Xbox,
            e.file_name().to_string_lossy(),
            base,
        ));
    }
    out
}

/// Aplica os metadados do manifesto à raiz verificada.
pub(crate) fn jogo_do_config(jogo: &DetectedGame, pasta: PathBuf, xml: &str) -> DetectedGame {
    let cfg = config(xml);
    let mut metadados = jogo.clone();
    if let Some(nome) = cfg.nome {
        metadados.nome = nome;
    }
    metadados.app_id = cfg.identidade;
    metadados.exe_indicado = cfg.exe.map(|x| pasta.join(x.replace('/', "\\")));
    metadados.pasta = pasta;
    metadados
}
/// `ERROR_NOT_READY`: leitor de cartão ou de disco vazio.
const SEM_MIDIA: i32 = 21;

/// Unidades com `XboxGames` na raiz.
pub fn pastas_xbox(lacunas: &Lacunas) -> Vec<PathBuf> {
    (b'A'..=b'Z')
        .map(|l| PathBuf::from(format!("{}:\\XboxGames", l as char)))
        .filter(|p| match std::fs::metadata(p) {
            Err(e) if e.raw_os_error() == Some(SEM_MIDIA) => false,
            r => lacunas.ler(p.display(), r).is_some_and(|m| m.is_dir()),
        })
        .collect()
}

pub fn varrer(lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    Ok(pastas_xbox(lacunas)
        .iter()
        .flat_map(|p| varrer_dir(p, lacunas))
        .collect())
}

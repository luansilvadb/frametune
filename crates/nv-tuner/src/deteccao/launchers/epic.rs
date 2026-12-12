//! Epic Games: `ProgramData\Epic\EpicGamesLauncher\Data\Manifests\*.item` (JSON).

use std::path::{Path, PathBuf};

use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher};

/// Converte um manifesto `.item` em jogo; `None` = não é jogo. Instalação
/// incompleta ou sem pasta é erro.
pub fn jogo_de_item(src: &str) -> Result<Option<DetectedGame>, String> {
    let v: serde_json::Value = serde_json::from_str(src).map_err(|e| e.to_string())?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty());
    if let Some(cats) = v.get("AppCategories").and_then(|x| x.as_array()) {
        if !cats.iter().any(|c| c.as_str() == Some("games")) {
            return Ok(None);
        }
    }
    let nome = s("DisplayName").or(s("AppName")).unwrap_or("?");
    if v.get("bIsIncompleteInstall").and_then(|x| x.as_bool()) == Some(true) {
        return Err(format!("instalação incompleta de {nome}"));
    }
    let pasta = s("InstallLocation").ok_or("InstallLocation ausente")?;
    let pasta = PathBuf::from(pasta.replace('/', "\\"));
    let mut j = DetectedGame::new(Launcher::Epic, nome, &pasta);
    j.app_id = s("AppName").map(str::to_string);
    j.exe_indicado = s("LaunchExecutable").map(|e| pasta.join(e.replace('/', "\\")));
    Ok(Some(j))
}

pub fn varrer_dir(manifests: &Path, lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    let Some(rd) = lacunas.ler(manifests.display(), std::fs::read_dir(manifests)) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for e in rd.filter_map(|e| lacunas.ler(manifests.display(), e)) {
        let p = e.path();
        if p.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("item"))
        {
            let r = std::fs::read_to_string(&p).map_err(|e| e.to_string());
            match r.and_then(|src| jogo_de_item(&src)) {
                Ok(j) => out.extend(j),
                Err(erro) => lacunas.anotar(p.display(), erro),
            }
        }
    }
    Ok(out)
}

pub fn varrer(lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    varrer_em(&super::program_data(), lacunas)
}

/// Varre a partir de um `ProgramData` informado.
pub(crate) fn varrer_em(
    program_data: &Path,
    lacunas: &Lacunas,
) -> Result<Vec<DetectedGame>, String> {
    varrer_dir(
        &program_data
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests"),
        lacunas,
    )
}

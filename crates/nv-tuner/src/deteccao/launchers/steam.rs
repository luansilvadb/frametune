//! Steam: registro → `libraryfolders.vdf` → `appmanifest_*.acf`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::deteccao::lacunas::Lacunas;
use crate::deteccao::model::{DetectedGame, Launcher, caminho_windows};
use crate::deteccao::registro::{self, Hive};
use crate::deteccao::vdf;

/// Pasta raiz da Steam pelo registro (barras e caixa normalizadas pelo chamador).
pub fn raiz(lacunas: &Lacunas) -> Option<PathBuf> {
    registro::texto(Hive::Hkcu, r"Software\Valve\Steam", "SteamPath", lacunas)
        .or_else(|| {
            registro::texto(
                Hive::Hklm,
                r"SOFTWARE\WOW6432Node\Valve\Steam",
                "InstallPath",
                lacunas,
            )
        })
        .map(|s| caminho_windows(&s))
}

/// Pastas de biblioteca listadas em `libraryfolders.vdf` (formato novo e antigo).
pub fn bibliotecas(src: &str) -> Result<Vec<PathBuf>, String> {
    let doc = vdf::parse(src)?;
    let raiz = doc
        .get("libraryfolders")
        .ok_or("chave 'libraryfolders' ausente")?;
    let mut out = Vec::new();
    for (k, v) in raiz.itens() {
        if !k.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let caminho = match v {
            vdf::Vdf::Texto(p) => Some(p.as_str()),
            vdf::Vdf::Objeto(_) => v.get_texto("path"),
        };
        if let Some(p) = caminho {
            out.push(caminho_windows(p));
        }
    }
    Ok(out)
}

/// Converte um `appmanifest_<id>.acf` em jogo; `None` = não é jogo. Instalação
/// pela metade (baixando ou atualizando) é erro: ainda não dá para ler a pasta.
pub fn jogo_de_manifesto(src: &str, biblioteca: &Path) -> Result<Option<DetectedGame>, String> {
    let doc = vdf::parse(src)?;
    let st = doc.get("AppState").ok_or("chave 'AppState' ausente")?;
    let appid = st.get_texto("appid").ok_or("appid ausente")?;
    let nome = st.get_texto("name").unwrap_or(appid);
    let installdir = st.get_texto("installdir").ok_or("installdir ausente")?;
    let nome_lc = nome.to_lowercase();
    // AppIDs que não são jogos (redistribuíveis, ferramentas), de `data/launchers.toml`.
    if super::dados::tabela()
        .steam_nao_jogos
        .iter()
        .any(|x| x == appid)
        || nome_lc.contains("redistributable")
        || nome_lc.contains("steamvr")
        || nome_lc.starts_with("proton")
    {
        return Ok(None);
    }
    let flags = st.get_texto("StateFlags").ok_or("StateFlags ausente")?;
    // Bit 4 = StateFullyInstalled.
    if flags
        .parse::<u32>()
        .map_err(|e| format!("StateFlags: {e}"))?
        & 4
        == 0
    {
        return Err(format!("instalação incompleta de {nome}"));
    }
    let pasta = biblioteca.join("steamapps").join("common").join(installdir);
    Ok(Some(
        DetectedGame::new(Launcher::Steam, nome, pasta).with_app_id(appid),
    ))
}

/// Varre todas as bibliotecas a partir da raiz da Steam.
pub fn varrer_raiz(raiz: &Path, lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    let lf = raiz.join("steamapps").join("libraryfolders.vdf");
    let mut libs = match std::fs::read_to_string(&lf) {
        Ok(s) => bibliotecas(&s)?,
        Err(e) => return Err(format!("{}: {e}", lf.display())),
    };
    if !libs.iter().any(|l| {
        crate::deteccao::model::pasta_canonica(l) == crate::deteccao::model::pasta_canonica(raiz)
    }) {
        libs.insert(0, raiz.to_path_buf());
    }
    let mut out = Vec::new();
    for lib in libs {
        let steamapps = lib.join("steamapps");
        let rd = match std::fs::read_dir(&steamapps) {
            Ok(rd) => rd,
            // Biblioteca listada e sem pasta: unidade fora do lugar.
            Err(e) => {
                lacunas.anotar(steamapps.display(), e);
                continue;
            }
        };
        for e in rd.filter_map(|e| lacunas.ler(steamapps.display(), e)) {
            let nome = e.file_name().to_string_lossy().to_lowercase();
            if !(nome.starts_with("appmanifest_") && nome.ends_with(".acf")) {
                continue;
            }
            // Manifesto corrompido não derruba a biblioteca.
            let r = std::fs::read_to_string(e.path()).map_err(|e| e.to_string());
            match r.and_then(|src| jogo_de_manifesto(&src, &lib)) {
                Ok(Some(mut j)) => {
                    j.icone_launcher = j.app_id.as_deref().and_then(|id| icone(raiz, id));
                    out.push(j);
                }
                Ok(None) => {}
                Err(erro) => lacunas.anotar(e.path().display(), erro),
            }
        }
    }
    let ids: HashSet<u32> = (out.iter())
        .filter_map(|j| j.app_id.as_deref()?.parse().ok())
        .collect();
    aplicar_sugestoes(&mut out, &super::steam_appinfo::ler(raiz, &ids));
    Ok(out)
}

/// Põe em cada jogo o primeiro exe de lançamento do `appinfo.vdf` que existe na
/// pasta e, pelo nome, pode ser o jogo (o launcher do jogo fica de fora).
pub fn aplicar_sugestoes(jogos: &mut [DetectedGame], lancamentos: &HashMap<u32, Vec<String>>) {
    for j in jogos {
        let Some(exes) = (j.app_id.as_deref())
            .and_then(|id| id.parse::<u32>().ok())
            .and_then(|id| lancamentos.get(&id))
        else {
            continue;
        };
        j.exe_sugerido = (exes.iter())
            .filter(|e| Path::new(e.as_str()).is_relative() && !e.contains(".."))
            .filter(|e| {
                let nome = Path::new(e.as_str()).file_name().unwrap_or_default();
                crate::deteccao::facts::exe::sugestao_pelo_nome(&nome.to_string_lossy())
            })
            .map(|e| j.pasta.join(e))
            .find(|p| p.is_file());
    }
}

/// Ícone do jogo no cache da biblioteca da Steam: o `.jpg` com nome de hash
/// SHA-1 no topo de `appcache\librarycache\<appid>` (formato atual) ou
/// `<appid>_icon.jpg` (formato antigo).
pub fn icone(raiz: &Path, appid: &str) -> Option<PathBuf> {
    let cache = raiz.join("appcache").join("librarycache");
    let antigo = cache.join(format!("{appid}_icon.jpg"));
    std::fs::read_dir(cache.join(appid))
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .find(|p| {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
                    let nome = p.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
                    ext.eq_ignore_ascii_case("jpg")
                        && nome.len() == 40
                        && nome.bytes().all(|b| b.is_ascii_hexdigit())
                })
        })
        .or_else(|| antigo.is_file().then_some(antigo))
}

pub fn varrer(lacunas: &Lacunas) -> Result<Vec<DetectedGame>, String> {
    match raiz(lacunas) {
        Some(r) => varrer_raiz(&r, lacunas),
        None => Ok(Vec::new()),
    }
}

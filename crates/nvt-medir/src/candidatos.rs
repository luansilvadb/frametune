//! Candidatos do guia do AtlasOS e como ligá-los e voltá-los.
//!
//! Antes de gravar, o nome de cada setting é conferido no próprio driver: se
//! o ID não for o esperado, nada é gravado. O original vai para
//! `originais.json` antes de qualquer gravação, e `voltar` o restaura.

use std::path::Path;

use nvt_drs::{NvApi, Session, SettingValue};
use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};

/// Classe de adaptadores de vídeo no registro.
const CLASSE_VIDEO: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
const PSTATE: &str = "DisableDynamicPstate";

/// Uma setting DRS no perfil base.
struct Drs {
    id: u32,
    /// Trecho que o nome da setting no driver precisa conter. `None` = a
    /// setting não tem nome no driver; o ID vem da fonte citada no candidato.
    nome_contem: Option<&'static str>,
    valor: u32,
}

struct Candidato {
    nome: &'static str,
    descricao: &'static str,
    drs: &'static [Drs],
    /// Grava `DisableDynamicPstate = 1` nas chaves de vídeo da NVIDIA.
    pstate: bool,
    /// Só vale depois de o driver recarregar o registro: o kit reinicia o
    /// driver de vídeo (`pnputil /restart-device`), sem reiniciar o PC.
    reiniciar: bool,
}

// IDs e valores: `NvApiDriverSettings.h` do SDK da NVAPI, salvo onde indicado.
const CANDIDATOS: &[Candidato] = &[
    Candidato {
        nome: "shader-cache-ilimitado",
        descricao: "Shader Cache Size: Unlimited (perfil global)",
        // PS_SHADERDISKCACHE_MAX_SIZE_MAX.
        drs: &[Drs {
            id: 0x00AC_8497,
            nome_contem: Some("shader disk cache"),
            valor: 0xFFFF_FFFF,
        }],
        pstate: false,
        reiniciar: false,
    },
    Candidato {
        nome: "filtragem-alto-desempenho",
        descricao: "Texture filtering - Quality: High performance (perfil global)",
        // QUALITY_ENHANCEMENTS_HIGHPERFORMANCE.
        drs: &[Drs {
            id: 0x00CE_2691,
            nome_contem: Some("texture filtering - quality"),
            valor: 0x14,
        }],
        pstate: false,
        reiniciar: false,
    },
    Candidato {
        nome: "energia-global",
        descricao: "Power management mode: Prefer maximum performance (perfil global)",
        // PREFERRED_PSTATE_PREFER_MAX.
        drs: &[Drs {
            id: 0x1057_EB71,
            nome_contem: Some("power management"),
            valor: 1,
        }],
        pstate: false,
        reiniciar: false,
    },
    Candidato {
        nome: "low-latency-on",
        descricao: "Low Latency Mode: On em vez de Ultra (perfil global; só DX9/DX11)",
        // Como o Painel grava "On": CPL State = On e Ultra desligado (sem nome no
        // driver; IDs no catálogo `regras/settings.toml`) e PRERENDERLIMIT = 1.
        drs: &[
            Drs {
                id: 0x0005_F543,
                nome_contem: None,
                valor: 1,
            },
            Drs {
                id: 0x1083_5000,
                nome_contem: None,
                valor: 0,
            },
            Drs {
                id: 0x007B_A09E,
                nome_contem: Some("pre-rendered frames"),
                valor: 1,
            },
        ],
        pstate: false,
        reiniciar: false,
    },
    Candidato {
        nome: "low-latency-ultra-completo",
        descricao: "Low Latency Mode: Ultra com Maximum pre-rendered frames = 1 (perfil global; só DX9/DX11)",
        // A regra atual grava CPL = Ultra e Enabled = On, sem PRERENDERLIMIT.
        drs: &[
            Drs {
                id: 0x0005_F543,
                nome_contem: None,
                valor: 2,
            },
            Drs {
                id: 0x1083_5000,
                nome_contem: None,
                valor: 1,
            },
            Drs {
                id: 0x007B_A09E,
                nome_contem: Some("pre-rendered frames"),
                valor: 1,
            },
        ],
        pstate: false,
        reiniciar: false,
    },
    Candidato {
        nome: "pstate0",
        descricao: "P-State 0 forçado: DisableDynamicPstate = 1 + CUDA - Force P2 State: Off",
        // CUDA - Force P2 State: sem nome no driver; ID e valor Off = 0 do
        // NVIDIA Profile Inspector (CustomSettingNames.xml).
        drs: &[Drs {
            id: 0x5016_6C5E,
            nome_contem: None,
            valor: 0,
        }],
        pstate: true,
        reiniciar: true,
    },
];

pub fn nomes() -> Vec<&'static str> {
    CANDIDATOS.iter().map(|c| c.nome).collect()
}

/// Valor antes do kit.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OriginalDrs {
    id: u32,
    /// Valor próprio do perfil base; `None` = não estava gravado.
    valor: Option<SettingValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OriginalRegistro {
    /// Subchave sob `CLASSE_VIDEO` (ex.: `0000`).
    subchave: String,
    valor: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Originais {
    candidato: String,
    drs: Vec<OriginalDrs>,
    registro: Vec<OriginalRegistro>,
}

fn arquivo(pasta: &Path) -> std::path::PathBuf {
    pasta.join("originais.json")
}

fn ler_originais(pasta: &Path) -> Result<Option<Originais>, String> {
    match std::fs::read(arquivo(pasta)) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| format!("originais.json ilegível: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("originais.json: {e}")),
    }
}

fn salvar_originais(pasta: &Path, o: &Originais) -> Result<(), String> {
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(o).map_err(|e| e.to_string())?;
    std::fs::write(arquivo(pasta), json).map_err(|e| format!("gravar originais.json: {e}"))
}

/// Candidato ligado agora, se houver.
pub fn estado(pasta: &Path) -> Result<Option<String>, String> {
    Ok(ler_originais(pasta)?.map(|o| o.candidato))
}

fn texto(e: nvt_drs::Error) -> String {
    e.to_string()
}

/// Confere que cada ID é a setting esperada no driver instalado.
fn conferir_nomes(s: &Session<'_>, c: &Candidato) -> Result<(), String> {
    for d in c.drs {
        let Some(esperado) = d.nome_contem else {
            continue;
        };
        let nome = s.api().setting_name(d.id).unwrap_or_default();
        if !nome.to_lowercase().contains(esperado) {
            return Err(format!(
                "0x{:08X} no driver se chama “{nome}”, não “…{esperado}…”: nada foi gravado",
                d.id
            ));
        }
    }
    Ok(())
}

/// Subchaves de vídeo da NVIDIA (`0000`, `0001`…).
fn subchaves_nvidia() -> Result<Vec<String>, String> {
    let classe = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(CLASSE_VIDEO, KEY_READ)
        .map_err(|e| format!("registro da classe de vídeo: {e}"))?;
    let mut v = Vec::new();
    for nome in classe.enum_keys().filter_map(Result::ok) {
        if nome.len() != 4 || !nome.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(k) = classe.open_subkey_with_flags(&nome, KEY_READ) else {
            continue;
        };
        let provedor: String = k.get_value("ProviderName").unwrap_or_default();
        if provedor.eq_ignore_ascii_case("NVIDIA") {
            v.push(nome);
        }
    }
    Ok(v)
}

/// Só lê: nome e valor atual de cada setting candidata, e o P-State.
pub fn conferir() -> Result<(), String> {
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    let base = s.base_profile().map_err(texto)?;
    for c in CANDIDATOS {
        println!("{} — {}", c.nome, c.descricao);
        for d in c.drs {
            let nome = s.api().setting_name(d.id).unwrap_or_else(|| "?".into());
            let ok = match d.nome_contem {
                Some(e) if nome.to_lowercase().contains(e) => "ok",
                Some(_) => "NOME DIFERENTE",
                None => "sem nome no driver (ID da fonte)",
            };
            let atual = s.get_setting(base, d.id).map_err(texto)?;
            let atual = atual.map_or("não definido".into(), |a| {
                format!(
                    "{:?}{}",
                    a.value.as_u32(),
                    if a.is_user_specified() {
                        " (próprio)"
                    } else {
                        ""
                    }
                )
            });
            println!(
                "  0x{:08X} “{nome}” {} · atual {atual} · candidato {}",
                d.id, ok, d.valor
            );
        }
        if c.pstate {
            for k in subchaves_nvidia()? {
                let v: Option<u32> = RegKey::predef(HKEY_LOCAL_MACHINE)
                    .open_subkey(format!(r"{CLASSE_VIDEO}\{k}"))
                    .ok()
                    .and_then(|k| k.get_value(PSTATE).ok());
                println!("  registro {k}\\{PSTATE}: {v:?} · candidato Some(1)");
            }
        }
    }
    Ok(())
}

/// `dica`: diz o que fazer antes de medir (só no uso manual).
pub fn ligar(pasta: &Path, nome: &str, dica: bool) -> Result<(), String> {
    let c = CANDIDATOS
        .iter()
        .find(|c| c.nome == nome)
        .ok_or_else(|| format!("candidato desconhecido “{nome}”: {}", nomes().join(", ")))?;
    if let Some(o) = ler_originais(pasta)? {
        return Err(format!(
            "“{}” já está ligado: rode `nvt-medir voltar` antes",
            o.candidato
        ));
    }
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    conferir_nomes(&s, c)?;
    let base = s.base_profile().map_err(texto)?;

    // 1. Originais, gravados antes de mexer.
    let mut o = Originais {
        candidato: c.nome.into(),
        drs: Vec::new(),
        registro: Vec::new(),
    };
    for d in c.drs {
        let atual = s.get_setting(base, d.id).map_err(texto)?;
        o.drs.push(OriginalDrs {
            id: d.id,
            valor: atual.filter(|a| a.is_user_specified()).map(|a| a.value),
        });
    }
    let chaves = if c.pstate {
        subchaves_nvidia()?
    } else {
        Vec::new()
    };
    if c.pstate && chaves.is_empty() {
        return Err("nenhuma chave de vídeo da NVIDIA no registro".into());
    }
    for k in &chaves {
        let v: Option<u32> = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(format!(r"{CLASSE_VIDEO}\{k}"))
            .ok()
            .and_then(|k| k.get_value(PSTATE).ok());
        o.registro.push(OriginalRegistro {
            subchave: k.clone(),
            valor: v,
        });
    }
    salvar_originais(pasta, &o)?;

    // 2. Gravações.
    for d in c.drs {
        s.set_setting_u32(base, d.id, d.valor).map_err(texto)?;
    }
    s.save().map_err(texto)?;
    for k in &chaves {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(format!(r"{CLASSE_VIDEO}\{k}"), KEY_SET_VALUE)
            .and_then(|r| r.set_value(PSTATE, &1u32))
            .map_err(|e| format!("registro {k}: {e}"))?;
    }

    // 3. Confere numa sessão nova.
    let s2 = Session::open(&api).map_err(texto)?;
    let base2 = s2.base_profile().map_err(texto)?;
    for d in c.drs {
        let lido = s2
            .get_setting(base2, d.id)
            .map_err(texto)?
            .and_then(|x| x.value.as_u32());
        if lido != Some(d.valor) {
            return Err(format!(
                "0x{:08X}: lido {lido:?} depois de gravar {} (rode `nvt-medir voltar`)",
                d.id, d.valor
            ));
        }
    }
    drop(s2);
    drop(s);
    if c.reiniciar {
        reiniciar_driver()?;
    }
    if !dica {
        return Ok(());
    }
    println!("ligado: {} — {}", c.nome, c.descricao);
    if c.reiniciar {
        println!("driver reiniciado; P-State agora: {}", pstate_atual());
    } else {
        println!("feche e abra o jogo antes de medir.");
    }
    Ok(())
}

pub fn voltar(pasta: &Path) -> Result<(), String> {
    let Some(o) = ler_originais(pasta)? else {
        println!("nada a voltar.");
        return Ok(());
    };
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    let base = s.base_profile().map_err(texto)?;
    for d in &o.drs {
        let atual = s.get_setting(base, d.id).map_err(texto)?;
        match (&d.valor, atual) {
            (Some(v), _) => s.set_setting(base, d.id, v).map_err(texto)?,
            (None, Some(a)) if a.is_user_specified() => {
                if a.predefined.is_some() {
                    s.restore_setting_default(base, d.id).map_err(texto)?;
                } else {
                    s.delete_setting(base, d.id).map_err(texto)?;
                }
            }
            (None, _) => {}
        }
    }
    s.save().map_err(texto)?;
    for r in &o.registro {
        let k = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(format!(r"{CLASSE_VIDEO}\{}", r.subchave), KEY_SET_VALUE)
            .map_err(|e| format!("registro {}: {e}", r.subchave))?;
        let feito = match r.valor {
            Some(v) => k.set_value(PSTATE, &v),
            None => match k.delete_value(PSTATE) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                x => x,
            },
        };
        feito.map_err(|e| format!("registro {}: {e}", r.subchave))?;
    }
    std::fs::remove_file(arquivo(pasta)).map_err(|e| format!("apagar originais.json: {e}"))?;
    drop(s);
    if !o.registro.is_empty() {
        reiniciar_driver()?;
    }
    println!("voltou ao original: {}", o.candidato);
    Ok(())
}

/// Reinicia o driver de vídeo da NVIDIA (`pnputil /restart-device`) para ele
/// reler o registro, e espera a NVAPI responder de novo. A tela pisca.
fn reiniciar_driver() -> Result<(), String> {
    use std::process::Command;
    let saida = Command::new("pnputil")
        .args(["/enum-devices", "/class", "Display"])
        .output()
        .map_err(|e| format!("pnputil: {e}"))?;
    let texto = String::from_utf8_lossy(&saida.stdout);
    let ids: Vec<&str> = texto
        .split_whitespace()
        .filter(|t| t.to_ascii_uppercase().starts_with(r"PCI\VEN_10DE"))
        .collect();
    if ids.is_empty() {
        return Err("nenhuma GPU NVIDIA no pnputil".into());
    }
    for id in ids {
        let st = Command::new("pnputil")
            .args(["/restart-device", id])
            .output()
            .map_err(|e| format!("pnputil: {e}"))?;
        if !st.status.success() {
            return Err(format!(
                "reiniciar o driver ({id}) falhou: {}",
                String::from_utf8_lossy(&st.stdout).trim()
            ));
        }
    }
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if NvApi::load().is_ok_and(|a| Session::open(&a).is_ok()) {
            // Tempo para a tela e o compositor voltarem.
            std::thread::sleep(std::time::Duration::from_secs(3));
            return Ok(());
        }
    }
    Err("o driver não voltou em 30 s".into())
}

/// P-State atual pelo `nvidia-smi` (ex.: `P0`).
fn pstate_atual() -> String {
    std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=pstate", "--format=csv,noheader"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|_| "?".into())
}

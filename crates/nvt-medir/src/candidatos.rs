//! Candidatos a regra (guia do AtlasOS, garimpo de settings DRS e
//! rejulgamento das regras atuais) e como ligá-los e voltá-los.
//!
//! Antes de gravar, o nome de cada setting é conferido no próprio driver: se
//! o ID não for o esperado, nada é gravado. O original vai para
//! `originais.json` antes de qualquer gravação, e `voltar` o restaura.

use std::path::Path;

use nvt_drs::{NvApi, Profile, Session, SettingValue};
use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};

/// Classe de adaptadores de vídeo no registro.
const CLASSE_VIDEO: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
const PSTATE: &str = "DisableDynamicPstate";

/// Valor que o candidato grava numa setting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Valor {
    Fixo(u32),
    /// Volta ao padrão do driver (tira o valor próprio do perfil base). Serve
    /// para rejulgar uma regra: mede o FrameTune sem ela.
    Padrao,
}

impl std::fmt::Display for Valor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Valor::Fixo(v) => write!(f, "{v}"),
            Valor::Padrao => f.write_str("padrão do driver"),
        }
    }
}

/// Uma setting DRS no perfil base.
struct Drs {
    id: u32,
    /// Trecho que o nome da setting no driver precisa conter. `None` = a
    /// setting não tem nome no driver; o ID vem da fonte citada no candidato.
    nome_contem: Option<&'static str>,
    valor: Valor,
}

struct Candidato {
    nome: &'static str,
    descricao: &'static str,
    drs: &'static [Drs],
    /// APIs do simulador em que o candidato pode mudar algo (vazio = todas).
    apis: &'static [&'static str],
    /// Regra do FrameTune que este candidato tira (rejulgamento): um ganho aqui
    /// quer dizer que a regra atrapalha.
    rejulga: Option<&'static str>,
    /// Fica fora de `auto todos` (só roda quando pedido pelo nome).
    so_pedido: bool,
    /// Grava `DisableDynamicPstate = 1` nas chaves de vídeo da NVIDIA.
    pstate: bool,
    /// Só vale depois de o driver recarregar o registro: o kit reinicia o
    /// driver de vídeo (`pnputil /restart-device`), sem reiniciar o PC.
    reiniciar: bool,
}

/// Candidato só de DRS, para todas as APIs.
const fn drs(nome: &'static str, descricao: &'static str, drs: &'static [Drs]) -> Candidato {
    Candidato {
        nome,
        descricao,
        drs,
        apis: &[],
        rejulga: None,
        so_pedido: false,
        pstate: false,
        reiniciar: false,
    }
}

const fn fixo(id: u32, nome_contem: Option<&'static str>, valor: u32) -> Drs {
    Drs {
        id,
        nome_contem,
        valor: Valor::Fixo(valor),
    }
}

const fn padrao(id: u32, nome_contem: Option<&'static str>) -> Drs {
    Drs {
        id,
        nome_contem,
        valor: Valor::Padrao,
    }
}

// IDs e valores: `NvApiDriverSettings.h` do SDK da NVAPI, salvo onde indicado.
// O nome de cada setting com nome no driver é conferido antes de gravar.
const CANDIDATOS: &[Candidato] = &[
    // ── Guia do AtlasOS, já medidos uma vez (rejulgados pelo critério novo) ──
    drs(
        "shader-cache-ilimitado",
        "Shader Cache Size: Unlimited (perfil global)",
        // PS_SHADERDISKCACHE_MAX_SIZE_MAX.
        &[fixo(0x00AC_8497, Some("shader disk cache"), 0xFFFF_FFFF)],
    ),
    drs(
        "energia-global",
        "Power management mode: Prefer maximum performance (perfil global)",
        // PREFERRED_PSTATE_PREFER_MAX.
        &[fixo(0x1057_EB71, Some("power management"), 1)],
    ),
    Candidato {
        apis: &["dx11"],
        ..drs(
            "low-latency-on",
            "Low Latency Mode: On em vez de Ultra (perfil global; só DX9/DX11)",
            // Como o Painel grava "On": CPL State = On e Ultra desligado (sem
            // nome no driver; IDs no catálogo `regras/settings.toml`) e
            // PRERENDERLIMIT = 1.
            &[
                fixo(0x0005_F543, None, 1),
                fixo(0x1083_5000, Some("frl low latency"), 0),
                fixo(0x007B_A09E, Some("pre-rendered frames"), 1),
            ],
        )
    },
    Candidato {
        // Ajuste de registro: fora do escopo atual (só DRS). Fica para
        // consulta manual, fora de `auto todos`.
        so_pedido: true,
        pstate: true,
        reiniciar: true,
        ..drs(
            "pstate0",
            "P-State 0 forçado: DisableDynamicPstate = 1 + CUDA - Force P2 State: Off",
            // CUDA - Force P2 State: sem nome no driver; ID e valor Off = 0 do
            // NVIDIA Profile Inspector (CustomSettingNames.xml).
            &[fixo(0x5016_6C5E, None, 0)],
        )
    },
    // ── Garimpo: settings DRS globais fora do guia do Atlas ──────────────────
    drs(
        "threaded-optimization-on",
        "Threaded optimization: On (perfil global; padrão Auto)",
        // OGL_THREAD_CONTROL_ENABLE.
        &[fixo(0x20C1_221E, Some("threaded optimization"), 1)],
    ),
    drs(
        "threaded-optimization-off",
        "Threaded optimization: Off (perfil global; padrão Auto)",
        // OGL_THREAD_CONTROL_DISABLE.
        &[fixo(0x20C1_221E, Some("threaded optimization"), 2)],
    ),
    Candidato {
        apis: &["vulkan"],
        ..drs(
            "vulkan-present-dxgi",
            "Vulkan/OpenGL present method: Prefer layered on DXGI Swapchain (perfil global; padrão Auto)",
            // OGL_CPL_PREFER_DXPRESENT_PREFER_ENABLED.
            &[fixo(0x20D6_90F8, Some("present method"), 1)],
        )
    },
    drs(
        "lod-bias-clamp",
        "Texture filtering - Negative LOD bias: Clamp (perfil global; padrão Allow)",
        // PS_TEXFILTER_NO_NEG_LODBIAS_ON.
        &[fixo(0x0019_BB68, Some("negative lod bias"), 1)],
    ),
    drs(
        "af-otimizacoes-on",
        "Texture filtering - Anisotropic filter e sample optimization: On (hoje Off por baseline-filtragem-pela-aplicacao)",
        // PS_TEXFILTER_BILINEAR_IN_ANISO_ON e PS_TEXFILTER_ANISO_OPTS2_ON.
        &[
            fixo(0x0084_CD70, Some("anisotropic filter optimization"), 1),
            fixo(0x00E7_3211, Some("anisotropic sample optimization"), 1),
        ],
    ),
    drs(
        "ansel-off",
        "Ansel: desligado (perfil global)",
        // ANSEL_ALLOW_DISALLOWED.
        &[fixo(0x1035_DB89, Some("ansel"), 0)],
    ),
    // ── Rejulgamento: o FrameTune sem cada regra que o simulador alcança ──────
    Candidato {
        rejulga: Some("baseline-baixa-latencia-ultra"),
        ..drs(
            "sem-baixa-latencia",
            "Sem a regra de baixa latência: Low Latency e pre-rendered frames no padrão do driver",
            &[
                padrao(0x0005_F543, None),
                padrao(0x1083_5000, Some("frl low latency")),
                padrao(0x007B_A09E, Some("pre-rendered frames")),
            ],
        )
    },
    Candidato {
        rejulga: Some("filtragem-alto-desempenho"),
        ..drs(
            "sem-filtragem-alto-desempenho",
            "Sem a regra de filtragem: Texture filtering - Quality no padrão do driver",
            &[padrao(0x00CE_2691, Some("texture filtering - quality"))],
        )
    },
    Candidato {
        rejulga: Some("sync-desligado"),
        ..drs(
            "sem-sync",
            "Sem a regra de sincronismo: V-Sync e G-SYNC no padrão do driver",
            &[
                padrao(0x00A8_79CF, Some("vertical sync")),
                padrao(0x1094_F157, Some("vrr global feature")),
                padrao(0x10A8_79CF, Some("g-sync")),
            ],
        )
    },
];

fn candidato(nome: &str) -> Option<&'static Candidato> {
    CANDIDATOS.iter().find(|c| c.nome == nome)
}

/// Candidatos de `auto todos`.
pub fn nomes_auto() -> Vec<&'static str> {
    CANDIDATOS
        .iter()
        .filter(|c| !c.so_pedido)
        .map(|c| c.nome)
        .collect()
}

/// O candidato roda nesta API do simulador?
pub fn vale_para(nome: &str, api: &str) -> bool {
    candidato(nome).is_some_and(|c| c.apis.is_empty() || c.apis.contains(&api))
}

/// Regra que o candidato tira, se for um rejulgamento.
pub fn rejulga(nome: &str) -> Option<&'static str> {
    candidato(nome).and_then(|c| c.rejulga)
}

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
            if let Some(p) = s
                .get_setting(base, d.id)
                .map_err(texto)?
                .and_then(|a| a.predefined)
                .and_then(|p| p.as_u32())
            {
                println!("    padrão do driver {p}");
            }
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
    let c = candidato(nome)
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
        match d.valor {
            Valor::Fixo(v) => s.set_setting_u32(base, d.id, v).map_err(texto)?,
            Valor::Padrao => tirar_proprio(&s, base, d.id)?,
        }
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
        let lido = s2.get_setting(base2, d.id).map_err(texto)?;
        let certo = match d.valor {
            Valor::Fixo(v) => lido.as_ref().and_then(|x| x.value.as_u32()) == Some(v),
            Valor::Padrao => lido.as_ref().is_none_or(|x| !x.is_user_specified()),
        };
        if !certo {
            let lido = lido.and_then(|x| x.value.as_u32());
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

/// Tira o valor próprio do perfil base: volta ao padrão do driver (ou apaga,
/// se a setting não tem padrão).
fn tirar_proprio(s: &Session<'_>, base: Profile<'_>, id: u32) -> Result<(), String> {
    match s.get_setting(base, id).map_err(texto)? {
        Some(a) if a.is_user_specified() => {
            if a.predefined.is_some() {
                s.restore_setting_default(base, id).map_err(texto)
            } else {
                s.delete_setting(base, id).map_err(texto)
            }
        }
        _ => Ok(()),
    }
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
        match &d.valor {
            Some(v) => s.set_setting(base, d.id, v).map_err(texto)?,
            None => tirar_proprio(&s, base, d.id)?,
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

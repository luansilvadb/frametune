//! Candidatos a regra (guia do AtlasOS, garimpo de settings DRS, ajustes do
//! Windows e rejulgamento das regras atuais) e como ligá-los e voltá-los.
//!
//! Cada candidato pertence a um **cenário** do simulador:
//! - `livre`: o simulador como é, sobre a base (as regras do repositório,
//!   aplicadas pelo `nvt-ambiente`; veja `ambiente.rs`);
//! - `jogo`: o simulador como um jogo competitivo, com outro nome de exe
//!   (`nvt-sim-jogo.exe` ou `nvt-bevy-jogo.exe`, veja `sim.rs`) no perfil DRS
//!   de teste, preparado pelo `nvt-ambiente`; a base dá a ele o que as regras
//!   dão a um jogo competitivo (ex.: energia em desempenho máximo);
//! - `legado`: DirectX 11 com a swap chain no modelo antigo (blt), como um
//!   jogo antigo em janela.
//!
//! Antes de gravar, o nome de cada setting é conferido no próprio driver: se
//! o ID não for o esperado, nada é gravado. O original vai para
//! `originais.json` antes de qualquer gravação, e `voltar_candidato` o
//! restaura. Os compostos (`ciclo-final*`, M15) não gravam nada aqui: trocam o
//! conjunto de regras inteiro pelo ambiente ([`Tipo::Regras`]).

use std::path::{Path, PathBuf};

use crate::sim::Simulador;
use nvt_ambiente::PERFIL_TESTE;
use nvt_drs::{NvApi, Profile, Session, SettingValue};
use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WRITE};

/// Classe de adaptadores de vídeo no registro.
const CLASSE_VIDEO: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
const PSTATE: &str = "DisableDynamicPstate";

/// Energia (Power management mode) e o valor que a regra
/// `energia-desempenho-maximo-por-jogo` grava nos jogos competitivos.
const ENERGIA: u32 = 0x1057_EB71;
const ENERGIA_MAXIMA: u32 = 1;

/// Cenário do simulador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cenario {
    Livre,
    Jogo,
    Legado,
}

impl Cenario {
    pub const TODOS: [Cenario; 3] = [Cenario::Livre, Cenario::Jogo, Cenario::Legado];

    pub fn nome(self) -> &'static str {
        match self {
            Cenario::Livre => "livre",
            Cenario::Jogo => "jogo",
            Cenario::Legado => "legado",
        }
    }

    /// APIs em que o cenário existe.
    pub fn apis(self) -> &'static [&'static str] {
        match self {
            Cenario::Legado => &["dx11"],
            _ => &crate::APIS,
        }
    }

    /// Argumentos extras do simulador.
    pub fn args_sim(self) -> &'static [&'static str] {
        match self {
            Cenario::Legado => &["--legado"],
            _ => &[],
        }
    }
}

/// Valor que o candidato grava numa setting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Valor {
    Fixo(u32),
    /// Volta ao padrão do driver (tira o valor próprio do perfil). Serve para
    /// rejulgar uma regra: mede a base sem ela.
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

/// Perfil DRS onde a setting é gravada.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Perfil {
    /// Perfil base (global).
    Base,
    /// Perfil de teste do cenário `jogo`.
    Teste,
}

/// Uma setting DRS.
pub(crate) struct Drs {
    id: u32,
    /// Trecho que o nome da setting no driver precisa conter. `None` = a
    /// setting não tem nome no driver; o ID vem da fonte citada no candidato.
    nome_contem: Option<&'static str>,
    valor: Valor,
    perfil: Perfil,
}

/// Raiz do registro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Raiz {
    Hklm,
    Hkcu,
}

impl Raiz {
    fn chave(self) -> RegKey {
        RegKey::predef(match self {
            Raiz::Hklm => HKEY_LOCAL_MACHINE,
            Raiz::Hkcu => HKEY_CURRENT_USER,
        })
    }
}

/// Um valor no registro. `{exe}` na chave vira o exe do jogo de teste do
/// simulador (só no cenário `jogo`).
pub(crate) struct Registro {
    pub(crate) raiz: Raiz,
    pub(crate) chave: &'static str,
    pub(crate) valor: &'static str,
    /// Item `nome=valor;` dentro de um REG_SZ; `None` = o valor é um DWORD.
    pub(crate) item: Option<&'static str>,
    pub(crate) dado: u32,
}

/// A regra que o candidato vira se for promovido (bloco `[[regra]]` de
/// `regras/base.toml`, sem `evidencia`, que vem da medição).
pub struct ModeloRegra {
    pub id: &'static str,
    pub descricao: &'static str,
    pub escopo: &'static str,
    pub impacto_visual: &'static str,
    pub motivo: &'static str,
    /// Linhas de `[regra.quando]` (vazio = sem condição).
    pub quando: &'static [(&'static str, &'static str)],
    /// Linhas de `[regra.aplicar]`.
    pub aplicar: &'static [(&'static str, &'static str)],
    /// Setting nova que a regra usa e o catálogo ainda não tem (varredura,
    /// fase E): o `decidir --aplicar` acrescenta o `[[setting]]`.
    pub setting: Option<&'static ModeloSetting>,
}

/// Um `[[setting]]` de `regras/settings.toml`.
pub struct ModeloSetting {
    pub nome: &'static str,
    pub id: u32,
    pub descricao: &'static str,
    /// `nome = valor`, só os valores citados pela fonte.
    pub valores: &'static [(&'static str, u32)],
}

/// Settings do catálogo que mexem em energia ou clock: em regra `global`, a
/// promoção vira consulta (PRD §6.4).
pub const SETTINGS_ENERGIA_CLOCK: &[&str] = &["energia", "platform_boost"];

/// Candidatos compostos da validação cumulativa (PRD §6.5, M15): sem corte,
/// nunca promovidos.
pub const COMPOSTOS: &[&str] = &["ciclo-final", "ciclo-final-jogo"];

pub fn eh_composto(nome: &str) -> bool {
    COMPOSTOS.contains(&nome)
}

/// O que ligar um candidato faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    /// Grava as settings DRS e os valores do registro do candidato (originais
    /// em `originais.json`).
    Ajustes,
    /// Composto (M15): aplica um conjunto de regras inteiro pelo ambiente
    /// (`Ambiente::aplicar`); voltar = aplicar de novo as regras da base
    /// (`--base-de`).
    Regras(Fonte),
}

/// De onde vem o conjunto de regras de um composto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fonte {
    /// `regras/` da árvore de trabalho.
    Arvore,
}

/// Conjunto de regras que o composto aplica; `None` = não é composto.
pub fn fonte_composto(nome: &str) -> Option<Fonte> {
    match candidato(nome)?.tipo {
        Tipo::Regras(f) => Some(f),
        Tipo::Ajustes => None,
    }
}

pub struct Candidato {
    pub nome: &'static str,
    descricao: &'static str,
    pub cenario: Cenario,
    pub tipo: Tipo,
    drs: &'static [Drs],
    registro: &'static [Registro],
    /// APIs do simulador em que o candidato pode mudar algo (vazio = todas as
    /// do cenário).
    apis: &'static [&'static str],
    /// Regra do FrameTune que este candidato tira (rejulgamento): um ganho aqui
    /// quer dizer que a regra atrapalha.
    pub rejulga: Option<&'static str>,
    /// Fica fora do `auto` (só roda quando pedido pelo nome).
    so_pedido: bool,
    /// Já foi medido e descartado: só volta ao `auto` com `--tudo`.
    pub arquivado: bool,
    /// Grava `DisableDynamicPstate = 1` nas chaves de vídeo da NVIDIA.
    pstate: bool,
    /// Só vale depois de o driver recarregar o registro: o kit reinicia o
    /// driver de vídeo (`pnputil /restart-device`), sem reiniciar o PC.
    reiniciar: bool,
    /// A regra que o candidato vira se for promovido.
    pub regra: Option<&'static ModeloRegra>,
    /// Mexe em energia ou clock (marcado assim na varredura, ou ajuste do
    /// Windows do filtro W5): na forma global, a promoção vira consulta.
    pub energia: bool,
}

/// Candidato só de DRS no perfil base, cenário `livre`, todas as APIs.
pub(crate) const fn drs(
    nome: &'static str,
    descricao: &'static str,
    drs: &'static [Drs],
) -> Candidato {
    Candidato {
        nome,
        descricao,
        cenario: Cenario::Livre,
        tipo: Tipo::Ajustes,
        drs,
        registro: &[],
        apis: &[],
        rejulga: None,
        so_pedido: false,
        arquivado: false,
        pstate: false,
        reiniciar: false,
        regra: None,
        energia: false,
    }
}

/// Candidato já medido e descartado (fica fora do `auto` padrão).
const fn arquivado(nome: &'static str, descricao: &'static str, d: &'static [Drs]) -> Candidato {
    Candidato {
        arquivado: true,
        ..drs(nome, descricao, d)
    }
}

pub(crate) const fn fixo(id: u32, nome_contem: Option<&'static str>, valor: u32) -> Drs {
    Drs {
        id,
        nome_contem,
        valor: Valor::Fixo(valor),
        perfil: Perfil::Base,
    }
}

/// Ajustes dos construtores, para os lotes da varredura (`varredura.rs`), que não
/// enxergam os campos privados.
impl Candidato {
    /// Só nestas APIs do simulador.
    pub(crate) const fn nas_apis(self, apis: &'static [&'static str]) -> Self {
        Candidato { apis, ..self }
    }

    /// Fora do `auto` padrão: roda só pelo nome (ou pelo nome do lote).
    pub(crate) const fn por_pedido(self) -> Self {
        Candidato {
            so_pedido: true,
            ..self
        }
    }

    /// Cenário `jogo` (perfil de teste e exe de jogo do simulador).
    pub(crate) const fn no_jogo(self) -> Self {
        Candidato {
            cenario: Cenario::Jogo,
            ..self
        }
    }

    /// Mexe em energia ou clock (F7/W5): na forma global, a promoção vira consulta.
    pub(crate) const fn de_energia(self) -> Self {
        Candidato {
            energia: true,
            ..self
        }
    }

    /// Valores do registro do Windows que o candidato grava direto (original em
    /// `originais.json`; não passa pela lista permitida do FrameTune).
    pub(crate) const fn com_registro(self, registro: &'static [Registro]) -> Self {
        Candidato { registro, ..self }
    }
}

const fn padrao(id: u32, nome_contem: Option<&'static str>) -> Drs {
    Drs {
        id,
        nome_contem,
        valor: Valor::Padrao,
        perfil: Perfil::Base,
    }
}

pub(crate) const fn no_teste(d: Drs) -> Drs {
    Drs {
        perfil: Perfil::Teste,
        ..d
    }
}

// ── Regras que os candidatos novos viram se promovidos ─────────────────────

const REGRA_PRIORIDADE: ModeloRegra = ModeloRegra {
    id: "windows-prioridade-alta-por-jogo",
    descricao: "Prioridade de CPU alta para o executável do jogo competitivo",
    escopo: "por_jogo",
    impacto_visual: "nenhum",
    motivo: "Com prioridade alta, a thread do jogo perde menos tempo para processos de fundo; vale para os executáveis da base competitiva.",
    quando: &[("jogo_competitivo", "true")],
    aplicar: &[("prioridade_cpu", "alta")],
    setting: None,
};

// `acima_do_normal = 6` do catálogo (`prioridade_cpu`, `regras/settings.toml`):
// valor de `CpuPriorityClass` citado no Microsoft Q&A (alta = 3, acima do
// normal = 6, normal = 2), varredura do Windows (busca aberta 1).
const REGRA_PRIORIDADE_ACIMA_NORMAL: ModeloRegra = ModeloRegra {
    id: "windows-prioridade-acima-normal-por-jogo",
    descricao: "Prioridade de CPU acima do normal para o executável do jogo competitivo",
    escopo: "por_jogo",
    impacto_visual: "nenhum",
    motivo: "Com prioridade acima do normal, a thread do jogo passa à frente dos processos de fundo de prioridade normal sem disputar com os de prioridade alta do sistema; vale para os executáveis da base competitiva.",
    quando: &[("jogo_competitivo", "true")],
    aplicar: &[("prioridade_cpu", "acima_do_normal")],
    setting: None,
};

const REGRA_PLATFORM_BOOST: ModeloRegra = ModeloRegra {
    id: "platform-boost-por-jogo",
    descricao: "Platform Boost ligado no perfil do jogo competitivo",
    escopo: "por_jogo",
    impacto_visual: "nenhum",
    motivo: "Platform Boost deixa o driver subir os clocks da plataforma durante o jogo competitivo; fica só no perfil do jogo, sem efeito fora dele.",
    quando: &[("jogo_competitivo", "true")],
    aplicar: &[("platform_boost", "on")],
    setting: None,
};

// IDs e valores: `NvApiDriverSettings.h` do SDK da NVAPI, salvo onde indicado.
// O nome de cada setting com nome no driver é conferido antes de gravar.
const CANDIDATOS: &[Candidato] = &[
    // ── Guia do AtlasOS, já medidos e descartados ────────────────────────────
    arquivado(
        "shader-cache-ilimitado",
        "Shader Cache Size: Unlimited (perfil global)",
        // PS_SHADERDISKCACHE_MAX_SIZE_MAX.
        &[fixo(0x00AC_8497, Some("shader disk cache"), 0xFFFF_FFFF)],
    ),
    arquivado(
        "energia-global",
        "Power management mode: Prefer maximum performance (perfil global)",
        // PREFERRED_PSTATE_PREFER_MAX.
        &[fixo(ENERGIA, Some("power management"), ENERGIA_MAXIMA)],
    ),
    Candidato {
        apis: &["dx11"],
        ..arquivado(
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
        // Exige reiniciar o driver: fora do `auto` (ajustes com reinício
        // estão fora do escopo).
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
    // ── Garimpo: settings DRS globais fora do guia do Atlas, descartados ─────
    arquivado(
        "threaded-optimization-on",
        "Threaded optimization: On (perfil global; padrão Auto)",
        // OGL_THREAD_CONTROL_ENABLE.
        &[fixo(0x20C1_221E, Some("threaded optimization"), 1)],
    ),
    arquivado(
        "threaded-optimization-off",
        "Threaded optimization: Off (perfil global; padrão Auto)",
        // OGL_THREAD_CONTROL_DISABLE.
        &[fixo(0x20C1_221E, Some("threaded optimization"), 2)],
    ),
    Candidato {
        apis: &["vulkan"],
        ..arquivado(
            "vulkan-present-dxgi",
            "Vulkan/OpenGL present method: Prefer layered on DXGI Swapchain (perfil global; padrão Auto)",
            // OGL_CPL_PREFER_DXPRESENT_PREFER_ENABLED.
            &[fixo(0x20D6_90F8, Some("present method"), 1)],
        )
    },
    arquivado(
        "lod-bias-clamp",
        "Texture filtering - Negative LOD bias: Clamp (perfil global; padrão Allow)",
        // PS_TEXFILTER_NO_NEG_LODBIAS_ON.
        &[fixo(0x0019_BB68, Some("negative lod bias"), 1)],
    ),
    arquivado(
        "af-otimizacoes-on",
        "Texture filtering - Anisotropic filter e sample optimization: On (hoje Off por baseline-filtragem-pela-aplicacao)",
        // PS_TEXFILTER_BILINEAR_IN_ANISO_ON e PS_TEXFILTER_ANISO_OPTS2_ON.
        &[
            fixo(0x0084_CD70, Some("anisotropic filter optimization"), 1),
            fixo(0x00E7_3211, Some("anisotropic sample optimization"), 1),
        ],
    ),
    arquivado(
        "ansel-off",
        "Ansel: desligado (perfil global)",
        // ANSEL_ALLOW_DISALLOWED.
        &[fixo(0x1035_DB89, Some("ansel"), 0)],
    ),
    // ── Ajustes do Windows (sem reinício, fora do que o AtlasOS aplica) ──────
    // Modo de Jogo e otimizações para jogos em janela não são alcançados pelo
    // simulador (checagem de 2026-12-03): o Windows não trata o nvt-sim como
    // jogo (sem recursos de jogo, Modo de Jogo sem efeito), e as otimizações
    // já vêm ligadas no Windows 11 26H2 e não promovem a swap chain antiga
    // dele (continua "Composed: Copy with GPU GDI"). Ficam só por pedido.
    Candidato {
        so_pedido: true,
        registro: &[Registro {
            raiz: Raiz::Hkcu,
            chave: r"Software\Microsoft\GameBar",
            valor: "AutoGameModeEnabled",
            item: None,
            dado: 0,
        }],
        ..drs(
            "game-mode-off",
            "Modo de Jogo do Windows desligado (HKCU GameBar AutoGameModeEnabled = 0; padrão ligado)",
            &[],
        )
    },
    Candidato {
        cenario: Cenario::Legado,
        so_pedido: true,
        registro: &[Registro {
            raiz: Raiz::Hkcu,
            chave: r"Software\Microsoft\DirectX\UserGpuPreferences",
            valor: "DirectXUserGlobalSettings",
            item: Some("SwapEffectUpgradeEnable"),
            dado: 1,
        }],
        ..drs(
            "owg-on",
            "Otimizações para jogos em janela ligadas (DirectXUserGlobalSettings SwapEffectUpgradeEnable=1)",
            &[],
        )
    },
    Candidato {
        cenario: Cenario::Jogo,
        registro: &[Registro {
            raiz: Raiz::Hklm,
            chave: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions",
            valor: "CpuPriorityClass",
            item: None,
            dado: 3,
        }],
        regra: Some(&REGRA_PRIORIDADE),
        ..drs(
            "prioridade-alta-jogo",
            "Prioridade de CPU alta para o exe do jogo (IFEO PerfOptions CpuPriorityClass = 3)",
            &[],
        )
    },
    Candidato {
        cenario: Cenario::Jogo,
        // CpuPriorityClass = 6 (acima do normal): Microsoft Q&A, "How to
        // permanently set priority processes using registry" (alta = 3, acima
        // do normal = 6, normal = 2); no catálogo como `acima_do_normal`.
        registro: &[Registro {
            raiz: Raiz::Hklm,
            chave: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions",
            valor: "CpuPriorityClass",
            item: None,
            dado: 6,
        }],
        regra: Some(&REGRA_PRIORIDADE_ACIMA_NORMAL),
        ..drs(
            "prioridade-acima-normal-jogo",
            "Prioridade de CPU acima do normal para o exe do jogo (IFEO PerfOptions CpuPriorityClass = 6)",
            &[],
        )
    },
    // ── Energia e clock por jogo (perfil de teste) ───────────────────────────
    Candidato {
        cenario: Cenario::Jogo,
        regra: Some(&REGRA_PLATFORM_BOOST),
        energia: true,
        ..drs(
            "platform-boost-jogo",
            "Platform Boost ligado no perfil do jogo de teste (catálogo platform_boost, 0x10834FFE = 1)",
            // Sem nome no driver; ID e valores do catálogo
            // (`regras/settings.toml`, NVIDIA Profile Inspector).
            &[no_teste(fixo(0x1083_4FFE, None, 1))],
        )
    },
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
    Candidato {
        cenario: Cenario::Jogo,
        rejulga: Some("energia-desempenho-maximo-por-jogo"),
        ..drs(
            "sem-energia-por-jogo",
            "Sem a regra de energia por jogo: Power management mode no padrão do driver no perfil do jogo",
            &[no_teste(padrao(ENERGIA, Some("power management")))],
        )
    },
    // ── Compostos da validação cumulativa (PRD §6.5, M15) ────────────────────
    // A base vem de `--base-de <rev>`; ligar aplica as regras da árvore pelo
    // ambiente e voltar aplica de novo as da base. Sem corte, nunca promovidos.
    Candidato {
        tipo: Tipo::Regras(Fonte::Arvore),
        so_pedido: true,
        ..drs(
            "ciclo-final",
            "Conjunto final: as regras da árvore de trabalho contra as da base (--base-de), no perfil global",
            &[],
        )
    },
    Candidato {
        cenario: Cenario::Jogo,
        tipo: Tipo::Regras(Fonte::Arvore),
        so_pedido: true,
        ..drs(
            "ciclo-final-jogo",
            "Conjunto final no jogo de teste: as regras da árvore contra as da base (--base-de), no global, no perfil de teste e no Windows",
            &[],
        )
    },
];

pub fn candidato(nome: &str) -> Option<&'static Candidato> {
    todos().find(|c| c.nome == nome)
}

/// Todos os candidatos: os deste arquivo e os dos lotes da varredura
/// (`varredura.rs`), nessa ordem. O inventário da fase E0 lê os IDs DRS de cada um.
pub(crate) fn todos() -> impl Iterator<Item = &'static Candidato> {
    CANDIDATOS.iter().chain(crate::varredura::candidatos())
}

impl Candidato {
    /// Settings DRS do candidato: ID, valor gravado (`None` = padrão do driver) e se vai no
    /// perfil de teste (`true`) ou no perfil base.
    pub(crate) fn settings_drs(&self) -> Vec<(u32, Option<u32>, bool)> {
        self.drs
            .iter()
            .map(|d| {
                let valor = match d.valor {
                    Valor::Fixo(v) => Some(v),
                    Valor::Padrao => None,
                };
                (d.id, valor, d.perfil == Perfil::Teste)
            })
            .collect()
    }
}

/// Candidatos do `auto`: sem os só-pedidos e, sem `tudo`, sem os arquivados.
pub fn nomes_auto(tudo: bool) -> Vec<&'static str> {
    todos()
        .filter(|c| !c.so_pedido && (tudo || !c.arquivado))
        .map(|c| c.nome)
        .collect()
}

/// O candidato roda nesta API do simulador?
pub fn vale_para(nome: &str, api: &str) -> bool {
    candidato(nome).is_some_and(|c| {
        c.cenario.apis().contains(&api) && (c.apis.is_empty() || c.apis.contains(&api))
    })
}

/// Descrição do candidato.
pub fn descricao(nome: &str) -> Option<&'static str> {
    candidato(nome).map(|c| c.descricao)
}

/// Regra que o candidato tira, se for um rejulgamento.
pub fn rejulga(nome: &str) -> Option<&'static str> {
    candidato(nome).and_then(|c| c.rejulga)
}

pub fn nomes() -> Vec<&'static str> {
    todos().map(|c| c.nome).collect()
}

/// Valor antes do kit.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OriginalDrs {
    id: u32,
    /// Valor próprio do perfil; `None` = não estava gravado.
    valor: Option<SettingValue>,
    /// Perfil de teste? (`false` = perfil base; arquivos antigos não têm o
    /// campo.)
    #[serde(default)]
    teste: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OriginalRegistro {
    /// Subchave sob `CLASSE_VIDEO` (ex.: `0000`).
    subchave: String,
    valor: Option<u32>,
}

/// Valor de registro antes do kit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Anterior {
    Dword(Option<u32>),
    Texto(Option<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OriginalReg {
    raiz: Raiz,
    chave: String,
    valor: String,
    anterior: Anterior,
    /// Chaves que não existiam e o kit criou (da mais funda para a raiz).
    criadas: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Originais {
    candidato: String,
    drs: Vec<OriginalDrs>,
    registro: Vec<OriginalRegistro>,
    #[serde(default)]
    reg: Vec<OriginalReg>,
}

fn arquivo(pasta: &Path) -> PathBuf {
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

/// Perfil onde a setting vai: o base ou o de teste (que precisa existir).
fn perfil<'s>(s: &'s Session<'_>, p: Perfil) -> Result<Profile<'s>, String> {
    match p {
        Perfil::Base => s.base_profile().map_err(texto),
        Perfil::Teste => s
            .find_profile_by_name(PERFIL_TESTE)
            .map_err(texto)?
            .ok_or_else(|| {
                format!("o perfil “{PERFIL_TESTE}” não existe: o cenário `jogo` não foi preparado")
            }),
    }
}

/// Chave do registro com `{exe}` trocado pelo exe do jogo de teste do
/// simulador.
fn chave_de(r: &Registro, exe_jogo: &str) -> String {
    r.chave.replace("{exe}", exe_jogo)
}

/// Um ajuste do Windows de um candidato, para o `PROMOVER-WINDOWS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AjusteWindows {
    /// `HKLM` ou `HKCU`.
    pub raiz: &'static str,
    /// Chave como no candidato (com `{exe}`, se for por exe).
    pub chave: &'static str,
    pub valor: &'static str,
    pub item: Option<&'static str>,
    pub dado: u32,
    pub por_exe: bool,
}

/// Ajustes do Windows que o candidato grava.
pub fn ajustes_windows(nome: &str) -> Vec<AjusteWindows> {
    candidato(nome)
        .map(|c| {
            c.registro
                .iter()
                .map(|r| AjusteWindows {
                    raiz: match r.raiz {
                        Raiz::Hklm => "HKLM",
                        Raiz::Hkcu => "HKCU",
                    },
                    chave: r.chave,
                    valor: r.valor,
                    item: r.item,
                    dado: r.dado,
                    por_exe: r.chave.contains("{exe}"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Itens `nome=valor;` de um REG_SZ, na ordem.
pub fn itens(texto: &str) -> Vec<(String, String)> {
    texto
        .split(';')
        .filter_map(|p| {
            let p = p.trim();
            if p.is_empty() {
                return None;
            }
            let (n, v) = p.split_once('=').unwrap_or((p, ""));
            Some((n.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// `texto` com o item `nome` igual a `valor`, preservando os outros e a
/// ordem; um item novo vai para o fim.
pub fn com_item(texto: &str, nome: &str, valor: &str) -> String {
    let mut v = itens(texto);
    match v.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(nome)) {
        Some(x) => x.1 = valor.to_owned(),
        None => v.push((nome.to_owned(), valor.to_owned())),
    }
    v.iter().map(|(n, x)| format!("{n}={x};")).collect()
}

fn ler_anterior(r: &Registro, chave: &str) -> Anterior {
    let k = r.raiz.chave().open_subkey_with_flags(chave, KEY_READ).ok();
    match r.item {
        None => Anterior::Dword(k.and_then(|k| k.get_value::<u32, _>(r.valor).ok())),
        Some(_) => Anterior::Texto(k.and_then(|k| k.get_value::<String, _>(r.valor).ok())),
    }
}

/// Chaves de `chave` para cima que ainda não existem (da mais funda à raiz).
fn chaves_ausentes(raiz: Raiz, chave: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut atual = chave.to_owned();
    while raiz
        .chave()
        .open_subkey_with_flags(&atual, KEY_READ)
        .is_err()
    {
        v.push(atual.clone());
        match atual.rsplit_once('\\') {
            Some((pai, _)) => atual = pai.to_owned(),
            None => break,
        }
    }
    v
}

fn gravar_registro(r: &Registro, chave: &str) -> Result<(), String> {
    let (k, _) = r
        .raiz
        .chave()
        .create_subkey_with_flags(chave, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("registro {chave}: {e}"))?;
    match r.item {
        None => k.set_value(r.valor, &r.dado),
        Some(item) => {
            let atual: String = k.get_value(r.valor).unwrap_or_default();
            k.set_value(r.valor, &com_item(&atual, item, &r.dado.to_string()))
        }
    }
    .map_err(|e| format!("registro {chave}\\{}: {e}", r.valor))
}

fn conferir_registro(r: &Registro, chave: &str) -> bool {
    let Ok(k) = r.raiz.chave().open_subkey_with_flags(chave, KEY_READ) else {
        return false;
    };
    match r.item {
        None => k.get_value::<u32, _>(r.valor).ok() == Some(r.dado),
        Some(item) => k.get_value::<String, _>(r.valor).is_ok_and(|t| {
            itens(&t)
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case(item) && *v == r.dado.to_string())
        }),
    }
}

fn voltar_registro(o: &OriginalReg) -> Result<(), String> {
    let raiz = o.raiz.chave();
    if let Ok(k) = raiz.open_subkey_with_flags(&o.chave, KEY_SET_VALUE) {
        let feito = match &o.anterior {
            Anterior::Dword(Some(v)) => k.set_value(&o.valor, v),
            Anterior::Texto(Some(t)) => k.set_value(&o.valor, t),
            Anterior::Dword(None) | Anterior::Texto(None) => match k.delete_value(&o.valor) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                x => x,
            },
        };
        feito.map_err(|e| format!("registro {}\\{}: {e}", o.chave, o.valor))?;
    }
    for c in &o.criadas {
        match raiz.delete_subkey(c) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("apagar a chave {c}: {e}"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Só lê: nome e valor atual de cada setting candidata, o registro (com o
/// exe de teste do simulador) e o P-State.
pub fn conferir(sim: Simulador) -> Result<(), String> {
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    for c in todos() {
        println!(
            "{} [{}{}] — {}",
            c.nome,
            c.cenario.nome(),
            if c.arquivado { ", arquivado" } else { "" },
            c.descricao
        );
        if let Tipo::Regras(Fonte::Arvore) = c.tipo {
            println!("  aplica as regras da árvore pelo ambiente (só com --base-de <rev>)");
        }
        for d in c.drs {
            let nome = s.api().setting_name(d.id).unwrap_or_else(|| "?".into());
            let ok = match d.nome_contem {
                Some(e) if nome.to_lowercase().contains(e) => "ok",
                Some(_) => "NOME DIFERENTE",
                None => "sem nome no driver (ID da fonte)",
            };
            let Ok(p) = perfil(&s, d.perfil) else {
                println!("  0x{:08X} “{nome}” {ok} · perfil de teste ausente", d.id);
                continue;
            };
            let atual = s.get_setting(p, d.id).map_err(texto)?;
            let padrao = atual.as_ref().and_then(|a| a.predefined.as_ref()?.as_u32());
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
            if let Some(p) = padrao {
                println!("    padrão do driver {p}");
            }
        }
        for r in c.registro {
            let chave = chave_de(r, sim.exe_jogo());
            println!(
                "  registro {:?}\\{chave}\\{}{}: {:?} · candidato {}",
                r.raiz,
                r.valor,
                r.item.map(|i| format!(" ({i})")).unwrap_or_default(),
                ler_anterior(r, &chave),
                r.dado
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
    drop(s);
    match nvt_ambiente::apps_do_perfil_de_teste()? {
        None => {
            println!("perfil “{PERFIL_TESTE}”: não existe (o cenário `jogo` não está preparado)")
        }
        Some(apps) if apps.is_empty() => println!("perfil “{PERFIL_TESTE}”: existe, sem apps"),
        Some(apps) => println!("perfil “{PERFIL_TESTE}”: {}", apps.join(", ")),
    }
    Ok(())
}

/// `dica`: diz o que fazer antes de medir (só no uso manual). `sim` dá o exe
/// de teste das chaves com `{exe}`.
pub fn ligar(pasta: &Path, nome: &str, dica: bool, sim: Simulador) -> Result<(), String> {
    let c = candidato(nome)
        .ok_or_else(|| format!("candidato desconhecido “{nome}”: {}", nomes().join(", ")))?;
    if c.tipo != Tipo::Ajustes {
        return Err(format!(
            "“{nome}” é composto (troca o conjunto de regras inteiro): só no `auto {nome} --base-de <rev>`"
        ));
    }
    if let Some(o) = ler_originais(pasta)? {
        return Err(format!(
            "“{}” já está ligado: rode `nvt-medir voltar` antes",
            o.candidato
        ));
    }
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    conferir_nomes(&s, c)?;

    // 1. Originais, gravados antes de mexer.
    let mut o = Originais {
        candidato: c.nome.into(),
        drs: Vec::new(),
        registro: Vec::new(),
        reg: Vec::new(),
    };
    for d in c.drs {
        let atual = s.get_setting(perfil(&s, d.perfil)?, d.id).map_err(texto)?;
        o.drs.push(OriginalDrs {
            id: d.id,
            valor: atual.filter(|a| a.is_user_specified()).map(|a| a.value),
            teste: d.perfil == Perfil::Teste,
        });
    }
    for r in c.registro {
        let chave = chave_de(r, sim.exe_jogo());
        o.reg.push(OriginalReg {
            raiz: r.raiz,
            chave: chave.clone(),
            valor: r.valor.to_owned(),
            anterior: ler_anterior(r, &chave),
            criadas: chaves_ausentes(r.raiz, &chave),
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
        let p = perfil(&s, d.perfil)?;
        match d.valor {
            Valor::Fixo(v) => s.set_setting_u32(p, d.id, v).map_err(texto)?,
            Valor::Padrao => tirar_proprio(&s, p, d.id)?,
        }
    }
    if !c.drs.is_empty() {
        s.save().map_err(texto)?;
    }
    for r in c.registro {
        gravar_registro(r, &chave_de(r, sim.exe_jogo()))?;
    }
    for k in &chaves {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(format!(r"{CLASSE_VIDEO}\{k}"), KEY_SET_VALUE)
            .and_then(|r| r.set_value(PSTATE, &1u32))
            .map_err(|e| format!("registro {k}: {e}"))?;
    }

    // 3. Confere numa sessão nova.
    let s2 = Session::open(&api).map_err(texto)?;
    for d in c.drs {
        let lido = s2
            .get_setting(perfil(&s2, d.perfil)?, d.id)
            .map_err(texto)?;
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
    for r in c.registro {
        let chave = chave_de(r, sim.exe_jogo());
        if !conferir_registro(r, &chave) {
            return Err(format!(
                "registro {chave}\\{}: não ficou {} (rode `nvt-medir voltar`)",
                r.valor, r.dado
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

/// Tira o valor próprio do perfil: volta ao padrão do driver (ou apaga, se a
/// setting não tem padrão).
fn tirar_proprio(s: &Session<'_>, p: Profile<'_>, id: u32) -> Result<(), String> {
    match s.get_setting(p, id).map_err(texto)? {
        Some(a) if a.is_user_specified() => {
            if a.predefined.is_some() {
                s.restore_setting_default(p, id).map_err(texto)
            } else {
                s.delete_setting(p, id).map_err(texto)
            }
        }
        _ => Ok(()),
    }
}

/// Volta o candidato ligado (se houver). Não mexe nas regras nem no preparo
/// (isso é do ambiente: `ambiente::voltar` faz as três etapas).
pub fn voltar_candidato(pasta: &Path) -> Result<Option<String>, String> {
    let Some(o) = ler_originais(pasta)? else {
        return Ok(None);
    };
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    for d in &o.drs {
        let p = perfil(&s, if d.teste { Perfil::Teste } else { Perfil::Base });
        // Perfil de teste já apagado: nada a voltar nele.
        let Ok(p) = p else { continue };
        match &d.valor {
            Some(v) => s.set_setting(p, d.id, v).map_err(texto)?,
            None => tirar_proprio(&s, p, d.id)?,
        }
    }
    if !o.drs.is_empty() {
        s.save().map_err(texto)?;
    }
    for r in &o.reg {
        voltar_registro(r)?;
    }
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
    Ok(Some(o.candidato))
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn item_preserva_os_vizinhos() {
        assert_eq!(
            com_item("VRROptimizeEnable=0;", "SwapEffectUpgradeEnable", "1"),
            "VRROptimizeEnable=0;SwapEffectUpgradeEnable=1;"
        );
        assert_eq!(
            com_item(
                "SwapEffectUpgradeEnable=0;VRROptimizeEnable=1;",
                "swapeffectupgradeenable",
                "1"
            ),
            "SwapEffectUpgradeEnable=1;VRROptimizeEnable=1;"
        );
        assert_eq!(com_item("", "A", "1"), "A=1;");
    }

    #[test]
    fn nomes_unicos_e_regras_coerentes() {
        let mut n = nomes();
        n.sort();
        n.dedup();
        assert_eq!(n.len(), todos().count());
        for c in todos() {
            // Rejulgamento não vira regra nova; candidato novo do auto padrão
            // precisa saber que regra vira.
            assert!(!(c.rejulga.is_some() && c.regra.is_some()), "{}", c.nome);
            if !c.arquivado && !c.so_pedido && c.rejulga.is_none() {
                assert!(c.regra.is_some(), "{} sem regra", c.nome);
            }
            assert!(todos().any(|x| x.nome == c.nome && !c.cenario.apis().is_empty()));
        }
    }

    #[test]
    fn padrao_do_auto_deixa_os_arquivados_de_fora() {
        let padrao = nomes_auto(false);
        assert!(padrao.contains(&"sem-sync"));
        assert!(padrao.contains(&"prioridade-alta-jogo"));
        // Não alcançados pelo simulador: só por pedido.
        assert!(!padrao.contains(&"owg-on"));
        assert!(!padrao.contains(&"game-mode-off"));
        assert!(!padrao.contains(&"ansel-off"));
        assert!(!padrao.contains(&"pstate0"));
        let tudo = nomes_auto(true);
        assert!(tudo.contains(&"ansel-off"));
        assert!(!tudo.contains(&"pstate0"));
    }

    #[test]
    fn apis_por_cenario() {
        assert!(vale_para("owg-on", "dx11"));
        assert!(!vale_para("owg-on", "dx12"));
        assert!(vale_para("prioridade-alta-jogo", "vulkan"));
        assert!(!vale_para("low-latency-on", "vulkan"));
    }

    #[test]
    fn chave_com_exe_do_bevy() {
        let c = candidato("prioridade-alta-jogo").unwrap();
        let chave = chave_de(&c.registro[0], Simulador::NvtSim.exe_jogo());
        assert!(chave.ends_with(r"\nvt-sim-jogo.exe\PerfOptions"));
        let chave = chave_de(&c.registro[0], Simulador::Bevy.exe_jogo());
        assert!(chave.ends_with(r"\nvt-bevy-jogo.exe\PerfOptions"));
        let a = ajustes_windows("prioridade-alta-jogo");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].raiz, "HKLM");
        assert!(a[0].por_exe);
        assert!(!ajustes_windows("game-mode-off")[0].por_exe);
    }

    #[test]
    fn prioridade_acima_normal_jogo() {
        let c = candidato("prioridade-acima-normal-jogo").unwrap();
        assert_eq!(c.cenario, Cenario::Jogo);
        assert!(!c.energia && c.drs.is_empty());
        let a = ajustes_windows("prioridade-acima-normal-jogo");
        assert_eq!(
            a,
            ajustes_windows("prioridade-alta-jogo")
                .into_iter()
                .map(|x| AjusteWindows { dado: 6, ..x })
                .collect::<Vec<_>>()
        );
        let m = c.regra.unwrap();
        assert_eq!(m.escopo, "por_jogo");
        assert_eq!(m.quando, [("jogo_competitivo", "true")]);
        assert_eq!(m.aplicar, [("prioridade_cpu", "acima_do_normal")]);
        // O valor existe no catálogo com o mesmo número.
        let cat: toml::Value =
            toml::from_str(include_str!("../../../regras/settings.toml")).unwrap();
        let s = cat["sistema"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["nome"].as_str() == Some("prioridade_cpu"))
            .unwrap();
        assert_eq!(s["valores"]["acima_do_normal"].as_integer(), Some(6));
        assert!(nomes_auto(false).contains(&"prioridade-acima-normal-jogo"));
    }

    #[test]
    fn platform_boost_jogo() {
        let c = candidato("platform-boost-jogo").unwrap();
        assert_eq!(c.cenario, Cenario::Jogo);
        assert!(c.energia);
        assert_eq!(c.drs.len(), 1);
        let d = &c.drs[0];
        assert_eq!(d.id, 0x1083_4FFE);
        assert_eq!(d.valor, Valor::Fixo(1));
        assert_eq!(d.perfil, Perfil::Teste);
        let m = c.regra.unwrap();
        assert_eq!(m.escopo, "por_jogo");
        assert_eq!(m.quando, [("jogo_competitivo", "true")]);
        assert_eq!(m.aplicar, [("platform_boost", "on")]);
        // A setting e o valor existem no catálogo.
        let cat: toml::Value =
            toml::from_str(include_str!("../../../regras/settings.toml")).unwrap();
        let s = cat["setting"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["nome"].as_str() == Some("platform_boost"))
            .unwrap();
        assert_eq!(s["id"].as_integer(), Some(0x1083_4FFE));
        assert_eq!(s["valores"]["on"].as_integer(), Some(1));
        assert!(nomes_auto(false).contains(&"platform-boost-jogo"));
    }

    #[test]
    fn modelos_usam_o_catalogo() {
        // Toda chave de `aplicar` de um modelo existe no catálogo (ou vem com
        // a setting nova do modelo).
        let cat: toml::Value =
            toml::from_str(include_str!("../../../regras/settings.toml")).unwrap();
        let nomes: Vec<&str> = ["setting", "sistema"]
            .iter()
            .flat_map(|t| cat[t].as_array().unwrap())
            .filter_map(|s| s["nome"].as_str())
            .collect();
        for c in todos() {
            let Some(m) = c.regra else { continue };
            for (k, _) in m.aplicar {
                let nova = m.setting.is_some_and(|s| s.nome == *k);
                assert!(nova || nomes.contains(k), "{}: {k}", c.nome);
            }
        }
        assert!(
            COMPOSTOS
                .iter()
                .all(|c| candidato(c).is_none() || eh_composto(c))
        );
    }

    #[test]
    fn compostos() {
        for (nome, cenario) in [
            ("ciclo-final", Cenario::Livre),
            ("ciclo-final-jogo", Cenario::Jogo),
        ] {
            let c = candidato(nome).unwrap();
            assert_eq!(c.cenario, cenario, "{nome}");
            assert_eq!(c.tipo, Tipo::Regras(Fonte::Arvore), "{nome}");
            assert_eq!(fonte_composto(nome), Some(Fonte::Arvore));
            assert!(c.so_pedido && c.regra.is_none() && c.rejulga.is_none());
            assert!(c.drs.is_empty() && c.registro.is_empty());
            assert!(eh_composto(nome));
            assert!(crate::auto::isento_do_corte(nome, false, false));
            assert!(!nomes_auto(true).contains(&nome));
        }
        // Todo composto é do tipo Regras, e só eles.
        for c in todos() {
            assert_eq!(
                eh_composto(c.nome),
                matches!(c.tipo, Tipo::Regras(_)),
                "{}",
                c.nome
            );
        }
        assert_eq!(fonte_composto("sem-sync"), None);
        assert_eq!(fonte_composto("nao-existe"), None);
    }

    #[test]
    fn originais_antigos_ainda_carregam() {
        let json =
            r#"{"candidato":"ansel-off","drs":[{"id":271900553,"valor":null}],"registro":[]}"#;
        let o: Originais = serde_json::from_str(json).unwrap();
        assert!(o.reg.is_empty());
        assert!(!o.drs[0].teste);
    }
}

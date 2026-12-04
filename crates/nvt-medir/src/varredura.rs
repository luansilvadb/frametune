//! Lotes da varredura (PRD `maximizar-experiencia-jogo` §7.E2 e §7.E4): os candidatos que
//! a triagem E1 deixou `pendente (lote N)` em `regras/varredura-inspector.md` (DRS) e o
//! lote do Windows da segunda passada (`local/varredura/windows-passada2.md`, candidato
//! N1).
//!
//! - Até 8 candidatos por lote e **um valor por candidato** (o mesmo ID com 2–3 valores vai
//!   no mesmo lote). Ordem do plano: (1) fila, apresentação e threads; (2) energia e clock
//!   por jogo (F7, lote próprio, cenário `jogo`, perfil de teste); (3) shader e compilação;
//!   (4) filtragem, texturas e LOD; (5) ocultas com valor em perfis predefinidos de jogos
//!   competitivos; (6) resto.
//! - Nome `drs-<id>-<valor>` (hex minúsculo; `-jogo` no cenário `jogo`). O valor vem só
//!   de fonte citada no comentário (enum do `.h`, `CustomSettingNames.xml`,
//!   `EnumAvailableSettingValues` ou valor predefinido pela NVIDIA em perfis
//!   predefinidos, com a contagem e os perfis lidos por `nvt-medir inventario --usos`);
//!   nada de valor inventado. Setting sem nome no driver usa `nome_contem = None`, e o
//!   comentário dá a prova de existência do registro.
//! - Todos ficam fora do `auto` padrão ([`Candidato::por_pedido`]): rodam pelo nome do
//!   lote (`nvt-medir auto lote-1 --sim bevy`, `checar lote-1 --sim bevy`) ou pelos nomes
//!   dos candidatos. Nenhum tem modelo de regra: um "Promover" sai como "PROMOVIDO À MÃO"
//!   (DRS, E3) ou `PROMOVER-WINDOWS` (E5).
//! - `LOTE_W1`: o medidor grava o registro do Windows **direto** (original em
//!   `originais.json`, `voltar` restaura); não passa pela lista permitida do FrameTune.

use crate::candidatos::{Candidato, Drs, Raiz, Registro, drs, fixo, no_teste};

/// Só DRS no perfil base, cenário `livre`, todas as APIs, fora do `auto` padrão. `d` tem
/// uma setting só (um valor por candidato); o nome do driver, quando há, é conferido
/// antes de gravar (`fixo(id, Some(trecho), valor)`).
const fn lote(nome: &'static str, descricao: &'static str, d: &'static [Drs]) -> Candidato {
    drs(nome, descricao, d).por_pedido()
}

// ── Lote 1 — (1) fila, apresentação e threads (DX11 e geral) ───────────────────────────
pub(crate) const LOTE_1: &[Candidato] = &[
    // Present Mode Async Dx10 (oculta; prova: enum interna, perfis predefinidos 1):
    // "On - Sync Call" predefinido no perfil de TitanFall. O Async10 é do DX10/DX11.
    lote(
        "drs-0005f512-53855200",
        "Present Mode Async Dx10: On - Sync Call (perfil global; só DX10/DX11)",
        &[fixo(0x0005_F512, None, 0x5385_5200)],
    )
    .nas_apis(&["dx11"]),
    // Experimental - Device Thread Queue Size (oculta; prova: perfis predefinidos 1):
    // 0x80000 predefinido no perfil de VALORANT.
    lote(
        "drs-006ea977-80000",
        "Device Thread Queue Size: 0x80000 (perfil global; valor do perfil de VALORANT)",
        &[fixo(0x006E_A977, None, 0x0008_0000)],
    ),
    // Max GPU CMD Size (oculta; prova: perfis predefinidos 1): "High Command Queue"
    // predefinido no perfil RemoteFX.
    lote(
        "drs-00c63a79-2",
        "Max GPU CMD Size: High Command Queue (perfil global)",
        &[fixo(0x00C6_3A79, None, 2)],
    ),
    // Threaded optimization: OGL_THREAD_CONTROL_ENABLE = 1 (`NvApiDriverSettings.h`;
    // CustomSettingNames.xml; EnumAvailableSettingValues; perfis predefinidos 16). Medido
    // antes do ciclo (`threaded-optimization-on`, arquivado): volta pelo F11.
    lote(
        "drs-20c1221e-1",
        "Threaded optimization: On (perfil global; padrão Auto)",
        &[fixo(0x20C1_221E, Some("threaded optimization"), 1)],
    ),
    // OGL_THREAD_CONTROL_DISABLE = 2 (mesmas fontes; perfis predefinidos 16). Volta pelo F11
    // (`threaded-optimization-off`, arquivado).
    lote(
        "drs-20c1221e-2",
        "Threaded optimization: Off (perfil global; padrão Auto)",
        &[fixo(0x20C1_221E, Some("threaded optimization"), 2)],
    ),
];

// ── Lote 2 — (1) apresentação do Vulkan ─────────────────────────────────────────────────
pub(crate) const LOTE_2: &[Candidato] = &[
    // Vulkan/OpenGL Present Method - Flags (oculta nas listas; prova: perfis predefinidos
    // 5): bits do CustomSettingNames.xml (3.0.2.1 e 3.0.2.3). DISABLE_FULLSCREEN_OPT = 0x1.
    lote(
        "drs-20324987-1",
        "Vulkan/OpenGL Present Method - Flags: DISABLE_FULLSCREEN_OPT (perfil global; Vulkan)",
        &[fixo(0x2032_4987, None, 0x1)],
    )
    .nas_apis(&["vulkan"]),
    // DISABLE_THREAD = 0x2 (desliga a thread de apresentação; CustomSettingNames.xml).
    lote(
        "drs-20324987-2",
        "Vulkan/OpenGL Present Method - Flags: DISABLE_THREAD (perfil global; Vulkan)",
        &[fixo(0x2032_4987, None, 0x2)],
    )
    .nas_apis(&["vulkan"]),
    // ENABLE_DFLIP_ALWAYS = 0x4 (parâmetros de direct flip; CustomSettingNames.xml).
    lote(
        "drs-20324987-4",
        "Vulkan/OpenGL Present Method - Flags: ENABLE_DFLIP_ALWAYS (perfil global; Vulkan)",
        &[fixo(0x2032_4987, None, 0x4)],
    )
    .nas_apis(&["vulkan"]),
    // Vulkan/OpenGL present method: OGL_CPL_PREFER_DXPRESENT_PREFER_DISABLED = 0 (`.h`;
    // CustomSettingNames.xml; EnumAvailableSettingValues), apresentação nativa em vez de Auto.
    lote(
        "drs-20d690f8-0",
        "Vulkan/OpenGL present method: Prefer native (perfil global; padrão Auto)",
        &[fixo(0x20D6_90F8, Some("present method"), 0)],
    )
    .nas_apis(&["vulkan"]),
    // OGL_CPL_PREFER_DXPRESENT_PREFER_ENABLED = 1 (mesmas fontes). Medido antes do ciclo
    // (`vulkan-present-dxgi`, arquivado): volta pelo F11.
    lote(
        "drs-20d690f8-1",
        "Vulkan/OpenGL present method: Prefer layered on DXGI Swapchain (perfil global; padrão Auto)",
        &[fixo(0x20D6_90F8, Some("present method"), 1)],
    )
    .nas_apis(&["vulkan"]),
];

// ── Lote 3 — (2) energia e clock por jogo (F7: só no perfil de teste, cenário `jogo`) ──
pub(crate) const LOTE_3: &[Candidato] = &[
    // PowerThrottle: SET_POWER_THROTTLE_FOR_PCIe_COMPLIANCE_ON = 1 (`.h`;
    // EnumAvailableSettingValues). Os valores 2 e 4 só aparecem nos perfis de OCCT e MSI
    // Kombustor (testes de estresse) e ficam de fora.
    drs(
        "drs-00ae785c-1-jogo",
        "PowerThrottle (conformidade PCIe): On no perfil do jogo de teste",
        &[no_teste(fixo(0x00AE_785C, Some("powerthrottle"), 1))],
    )
    .no_jogo()
    .de_energia()
    .por_pedido(),
    // External Quiet Mode (XQM): EXTERNAL_QUIET_MODE_ON = 1 (`.h`; EnumAvailableSettingValues).
    drs(
        "drs-10115c8d-1-jogo",
        "External Quiet Mode (XQM): On no perfil do jogo de teste",
        &[no_teste(fixo(0x1011_5C8D, Some("external quiet mode"), 1))],
    )
    .no_jogo()
    .de_energia()
    .por_pedido(),
];

// ── Lote 4 — (3) shader e compilação ────────────────────────────────────────────────────
pub(crate) const LOTE_4: &[Candidato] = &[
    // Experimental - The amount of VA space in bytes reserved for the shader heap (oculta;
    // prova: perfis predefinidos 69). O Reference.xml chama 0x20000000 de "DX12 Default
    // Size": valor do DX12. 0x40000000 predefinido em 57 perfis (jogos: Overwatch 2, PUBG,
    // Rocket League, THE FINALS, VALORANT).
    lote(
        "drs-001abc0f-40000000",
        "Shader heap VA space: 0x40000000 (1 GB; perfil global; DX12)",
        &[fixo(0x001A_BC0F, None, 0x4000_0000)],
    )
    .nas_apis(&["dx12"]),
    // 0x80000000 predefinido em 11 perfis (jogos: Apex Legends, Fortnite, Marvel Rivals).
    lote(
        "drs-001abc0f-80000000",
        "Shader heap VA space: 0x80000000 (2 GB; perfil global; DX12)",
        &[fixo(0x001A_BC0F, None, 0x8000_0000)],
    )
    .nas_apis(&["dx12"]),
    // PS Async Shader Scheduler Flags (oculta; prova: perfis predefinidos 11):
    // DISABLE_MULTI_APP_THREAD_HEURISTIC = 0x800 predefinido em 9 perfis (jogos: Fortnite).
    lote(
        "drs-00313536-800",
        "PS Async Shader Scheduler Flags: DISABLE_MULTI_APP_THREAD_HEURISTIC (perfil global)",
        &[fixo(0x0031_3536, None, 0x800)],
    ),
    // Experimental - Max optional shader compilation threads allowed (oculta; prova: perfis
    // predefinidos 3): 1 predefinido em Apex Legends e Call of Duty: Black Ops 4.
    lote(
        "drs-00313537-1",
        "Max optional shader compilation threads: 1 (perfil global)",
        &[fixo(0x0031_3537, None, 1)],
    ),
    // 4 predefinido no perfil de Counter-Strike 2.
    lote(
        "drs-00313537-4",
        "Max optional shader compilation threads: 4 (perfil global)",
        &[fixo(0x0031_3537, None, 4)],
    ),
    // Constant Folding - GPU Pixel Shaders (oculta; prova: perfis predefinidos 7):
    // ENABLED_ALWAYS = 2 predefinido em 3 perfis (Sniper Elite 4 DX12, Strange Brigade,
    // The Division).
    lote(
        "drs-0092d8b9-2",
        "Constant Folding - GPU Pixel Shaders: ENABLED_ALWAYS (perfil global)",
        &[fixo(0x0092_D8B9, None, 2)],
    ),
    // Experimental - Static Object Threshold (oculta; prova: perfis predefinidos 5): 0x100
    // predefinido em 4 perfis (CoD: Ghosts, Dragon Age: Inquisition, Far Cry 4, The Crew).
    lote(
        "drs-00a89790-100",
        "Static Object Threshold: 0x100 (perfil global)",
        &[fixo(0x00A8_9790, None, 0x100)],
    ),
    // Offline Shader Compile: PS_OFFLINE_SHADER_COMPILER_OFF = 0x07184358 (`.h`;
    // EnumAvailableSettingValues; padrão On).
    lote(
        "drs-00d74ef6-7184358",
        "Offline Shader Compile: Off (perfil global; padrão On)",
        &[fixo(
            0x00D7_4EF6,
            Some("offline shader compile"),
            0x0718_4358,
        )],
    ),
];

// ── Lote 5 — (3) shader (fim), (4) filtragem e LOD, (5) ocultas de jogos competitivos ──
pub(crate) const LOTE_5: &[Candidato] = &[
    // Shader Cache - Pre-compile Shader Options (oculta: a NVAPI pública recusa; prova:
    // enum interna, nome): Disabled = 0 (CustomSettingNames.xml 3.0.2.1 e 3.0.2.3).
    lote(
        "drs-00ead189-0",
        "Pre-compile Shader Options: Disabled (perfil global)",
        &[fixo(0x00EA_D189, Some("pre-compile shader"), 0)],
    ),
    // High = 3 (CustomSettingNames.xml).
    lote(
        "drs-00ead189-3",
        "Pre-compile Shader Options: High (perfil global)",
        &[fixo(0x00EA_D189, Some("pre-compile shader"), 3)],
    ),
    // Texture filtering - Negative LOD bias: PS_TEXFILTER_NO_NEG_LODBIAS_ON = 1 (`.h`;
    // CustomSettingNames.xml; EnumAvailableSettingValues). Volta pelo F11 (`lod-bias-clamp`).
    lote(
        "drs-0019bb68-1",
        "Texture filtering - Negative LOD bias: Clamp (perfil global; padrão Allow)",
        &[fixo(0x0019_BB68, Some("negative lod bias"), 1)],
    ),
    // Texture filtering - Trilinear optimization: ON = 1 (`.h`; CustomSettingNames.xml;
    // EnumAvailableSettingValues; padrão do driver 0).
    lote(
        "drs-002ecaf2-1",
        "Texture filtering - Trilinear optimization: On (perfil global)",
        &[fixo(0x002E_CAF2, Some("trilinear optimization"), 1)],
    ),
    // Texture filtering - LOD Bias (DX): +1.0000 = 0x08 (CustomSettingNames.xml; unidade
    // 1/8). LOD positivo: mips menos detalhados, menos banda de textura (perda visual).
    lote(
        "drs-00738e8f-8",
        "Texture filtering - LOD Bias (DX): +1.0 (perfil global)",
        &[fixo(0x0073_8E8F, Some("lod bias"), 0x08)],
    ),
    // +3.0000 = 0x18 (CustomSettingNames.xml; o maior valor positivo da lista).
    lote(
        "drs-00738e8f-18",
        "Texture filtering - LOD Bias (DX): +3.0 (perfil global)",
        &[fixo(0x0073_8E8F, Some("lod bias"), 0x18)],
    ),
    // 0x000C0584 (oculta, sem nome; prova: perfis predefinidos 4): 0x37299934 predefinido
    // em Marvel Rivals, Ghost Recon: Advanced Warfighter, Starfield e Tekken 8.
    lote(
        "drs-000c0584-37299934",
        "Oculta 0x000C0584 = 0x37299934 (perfil global; valor do perfil de Marvel Rivals)",
        &[fixo(0x000C_0584, None, 0x3729_9934)],
    ),
    // Dispatch Helper - Flags (oculta; prova: perfis predefinidos 5):
    // DISABLE_CORE_DISPATCH_FOR_DX11_AUTO_SCG = 2 ("pre-DX12 devices") predefinido em 5
    // perfis (Rainbow Six Siege, Monster Hunter World, Nioh, The Anacrusis, The Ascent).
    lote(
        "drs-005d35de-2",
        "Dispatch Helper - Flags: DISABLE_CORE_DISPATCH_FOR_DX11_AUTO_SCG (perfil global; DX11)",
        &[fixo(0x005D_35DE, None, 2)],
    )
    .nas_apis(&["dx11"]),
];

// ── Lote 6 — (5) ocultas de jogos competitivos e (6) resto ─────────────────────────────
pub(crate) const LOTE_6: &[Candidato] = &[
    // 0x005E3DFF (oculta, sem nome; prova: perfis predefinidos 15): 0 ("Disabled" no
    // Reference.xml) predefinido em 14 perfis (PUBG, Ashes, Forza, Hitman, SotTR…).
    lote(
        "drs-005e3dff-0",
        "Oculta 0x005E3DFF = 0 (perfil global; valor do perfil de PUBG)",
        &[fixo(0x005E_3DFF, None, 0)],
    ),
    // 0x008E7FC9 (oculta, sem nome; prova: perfis predefinidos 30): 2 predefinido em 24
    // perfis (Overwatch 2, PUBG, Rocket League, THE FINALS, RDR2, Control…).
    lote(
        "drs-008e7fc9-2",
        "Oculta 0x008E7FC9 = 2 (perfil global; valor de 4 jogos competitivos)",
        &[fixo(0x008E_7FC9, None, 2)],
    ),
    // 0x10255BA4 (oculta, sem nome; prova: perfis predefinidos 8): 1 predefinido em 8
    // perfis (THE FINALS, Ghost of Tsushima, Horizon Forbidden West, Ratchet & Clank…).
    lote(
        "drs-10255ba4-1",
        "Oculta 0x10255BA4 = 1 (perfil global; valor do perfil de THE FINALS)",
        &[fixo(0x1025_5BA4, None, 1)],
    ),
    // 0x10828F18 (oculta, sem nome; prova: perfis predefinidos 16): 1 predefinido em 16
    // perfis (Rainbow Six Siege, Gears of War 4/5, Metro Exodus, Wolfenstein II…).
    lote(
        "drs-10828f18-1",
        "Oculta 0x10828F18 = 1 (perfil global; valor do perfil de Rainbow Six Siege)",
        &[fixo(0x1082_8F18, None, 1)],
    ),
    // 0x000BC863 (oculta, sem nome; prova: perfis predefinidos 15): 1 predefinido em 15
    // perfis (Assassin's Creed Shadows, Battlefield 6, Diablo 4, Star Wars Outlaws…).
    lote(
        "drs-000bc863-1",
        "Oculta 0x000BC863 = 1 (perfil global)",
        &[fixo(0x000B_C863, None, 1)],
    ),
    // 0x00172938 (oculta, sem nome nem no Reference.xml; prova: perfis predefinidos 6): 0
    // predefinido em 6 perfis (Alan Wake 2, AC Shadows, Borderlands 4, Dune: Awakening,
    // Halo Infinite, Mafia: The Old Country).
    lote(
        "drs-00172938-0",
        "Oculta 0x00172938 = 0 (perfil global)",
        &[fixo(0x0017_2938, None, 0)],
    ),
    // 0x00481376 (oculta, sem nome; prova: perfis predefinidos 7): 0 predefinido em 7
    // perfis (Diablo II: Resurrected, Forza Motorsport, The Ascent, Uncharted…).
    lote(
        "drs-00481376-0",
        "Oculta 0x00481376 = 0 (perfil global)",
        &[fixo(0x0048_1376, None, 0)],
    ),
    // Experimental - Deferred Barrier Execution (oculta; prova: perfis predefinidos 7):
    // 0x20020 predefinido em 6 perfis (Cyberpunk 2077, Forza Horizon 4/5, RoTR, Talos 2,
    // Uncharted).
    lote(
        "drs-0049c741-20020",
        "Deferred Barrier Execution: 0x20020 (perfil global)",
        &[fixo(0x0049_C741, None, 0x0002_0020)],
    ),
];

// ── Lote 7 — (6) resto ───────────────────────────────────────────────────────────────────
pub(crate) const LOTE_7: &[Candidato] = &[
    // 0x0069367A (oculta, sem nome; prova: perfis predefinidos 13): 0 predefinido em 13
    // perfis (Arc Raiders, F1 23/24, Forza Horizon 6, MSFS 2024…).
    lote(
        "drs-0069367a-0",
        "Oculta 0x0069367A = 0 (perfil global)",
        &[fixo(0x0069_367A, None, 0)],
    ),
    // 0x00BADBE4 (oculta, sem nome; prova: perfis predefinidos 10): 0x40000003 predefinido
    // em 9 perfis (Battlefield 6, Forza Horizon 4/5, Forza Motorsport, RoTR, SotTR…).
    lote(
        "drs-00badbe4-40000003",
        "Oculta 0x00BADBE4 = 0x40000003 (perfil global)",
        &[fixo(0x00BA_DBE4, None, 0x4000_0003)],
    ),
    // CPU To GPU Upload Buffer Size (oculta; prova: perfis predefinidos 13): "Large Upload
    // Buffer" = 0x100000 predefinido em 13 perfis (AC III/IV, CoD: AW/BO2/Ghosts, Crysis 3…).
    lote(
        "drs-00db3858-100000",
        "CPU To GPU Upload Buffer Size: Large Upload Buffer (perfil global)",
        &[fixo(0x00DB_3858, None, 0x0010_0000)],
    ),
    // 0x00E942FE (oculta, sem nome; prova: perfis predefinidos 7): 1 predefinido em 7
    // perfis (Cyberpunk 2077, Hitman 3, Horizon Forbidden West, Metro Exodus, RDR2…).
    lote(
        "drs-00e942fe-1",
        "Oculta 0x00E942FE = 1 (perfil global)",
        &[fixo(0x00E9_42FE, None, 1)],
    ),
    // 0x10255BB7 (oculta, sem nome; prova: perfis predefinidos 6): 1 predefinido em 6
    // perfis (A Plague Tale: Requiem, F1 23/24/25, MSFS, NARAKA).
    lote(
        "drs-10255bb7-1",
        "Oculta 0x10255BB7 = 1 (perfil global)",
        &[fixo(0x1025_5BB7, None, 1)],
    ),
    // 0x10D34DEA (oculta, sem nome; prova: perfis predefinidos 17): 8 predefinido em 7
    // perfis (Street Fighter IV/V/X Tekken, Heroes of the Storm, RoTR, AutoCAD). O valor 4
    // só aparece em apps de desktop (Edge, Outlook…) e fica de fora.
    lote(
        "drs-10d34dea-8",
        "Oculta 0x10D34DEA = 8 (perfil global)",
        &[fixo(0x10D3_4DEA, None, 8)],
    ),
    // 0x10D949E1 (oculta, sem nome; prova: perfis predefinidos 13): 0 predefinido em 13
    // perfis (CoD: Infinite Warfare, Far Cry Primal, MGS V, War Thunder…).
    lote(
        "drs-10d949e1-0",
        "Oculta 0x10D949E1 = 0 (perfil global)",
        &[fixo(0x10D9_49E1, None, 0)],
    ),
];

/// `Win32PrioritySeparation` (quantum e impulso do primeiro plano), DWORD em HKLM.
const PRIORITY_CONTROL: &str = r"SYSTEM\CurrentControlSet\Control\PriorityControl";

// ── Lote W1 — Windows (busca aberta, segunda passada, candidato N1) ─────────────────────
// Fonte dos valores: Microsoft, blog Windows Embedded, "Master Your Quantum" (2006), tabela
// dos valores funcionais e "does not require a restart"; Windows 2000 Registry Reference
// (`Win32PrioritySeparation`, REG_DWORD, AABBCC); djdallmann/GamingPCSetup (atualiza em
// tempo real, conferido no kernel); 0x16 e 0x28 também em Blur Busters. O padrão do
// cliente (0x2) equivale ao 0x26 que o AtlasOS grava; os dois valores abaixo o Atlas não
// aplica (`windows-passada2.md`, C1 e N1). Global (todo processo em primeiro plano),
// cenário `livre`, sem energia nem clock.
pub(crate) const LOTE_W1: &[Candidato] = &[
    // 0x16 (22): quantum longo e variável, primeiro plano 3:1 (36/6 na tabela).
    drs(
        "win32ps-16",
        "Win32PrioritySeparation = 0x16: quantum longo e variável, primeiro plano 3:1 (HKLM PriorityControl; atual 0x26)",
        &[],
    )
    .com_registro(&[Registro {
        raiz: Raiz::Hklm,
        chave: PRIORITY_CONTROL,
        valor: "Win32PrioritySeparation",
        item: None,
        dado: 0x16,
    }])
    .por_pedido(),
    // 0x28 (40): quantum curto e fixo, sem impulso (18/18 na tabela).
    drs(
        "win32ps-28",
        "Win32PrioritySeparation = 0x28: quantum curto e fixo, sem impulso do primeiro plano (HKLM PriorityControl; atual 0x26)",
        &[],
    )
    .com_registro(&[Registro {
        raiz: Raiz::Hklm,
        chave: PRIORITY_CONTROL,
        valor: "Win32PrioritySeparation",
        item: None,
        dado: 0x28,
    }])
    .por_pedido(),
];

/// Um lote: o nome que o `auto` e o `checar` aceitam, o tema (ordem do plano) e os
/// candidatos.
pub(crate) struct Lote {
    pub(crate) nome: &'static str,
    pub(crate) tema: &'static str,
    pub(crate) candidatos: &'static [Candidato],
}

/// Os lotes, na ordem de medição.
pub(crate) const LOTES: &[Lote] = &[
    Lote {
        nome: "lote-1",
        tema: "(1) fila, apresentação e threads: DX11 e geral",
        candidatos: LOTE_1,
    },
    Lote {
        nome: "lote-2",
        tema: "(1) apresentação do Vulkan",
        candidatos: LOTE_2,
    },
    Lote {
        nome: "lote-3",
        tema: "(2) energia e clock por jogo (F7, cenário `jogo`)",
        candidatos: LOTE_3,
    },
    Lote {
        nome: "lote-4",
        tema: "(3) shader e compilação",
        candidatos: LOTE_4,
    },
    Lote {
        nome: "lote-5",
        tema: "(3) shader (fim), (4) filtragem e LOD, (5) ocultas de jogos competitivos",
        candidatos: LOTE_5,
    },
    Lote {
        nome: "lote-6",
        tema: "(5) ocultas de jogos competitivos e (6) resto",
        candidatos: LOTE_6,
    },
    Lote {
        nome: "lote-7",
        tema: "(6) resto",
        candidatos: LOTE_7,
    },
    Lote {
        nome: "lote-w1",
        tema: "Windows: Win32PrioritySeparation (busca aberta, N1)",
        candidatos: LOTE_W1,
    },
];

/// Maior número de candidatos num lote (PRD §7.E2).
pub(crate) const MAXIMO_POR_LOTE: usize = 8;

/// Candidatos de um lote pelo nome (`lote-3`, `LOTE_3`, `lote-w1`…).
pub(crate) fn lote_por_nome(nome: &str) -> Option<&'static [Candidato]> {
    let n = nome.to_ascii_lowercase().replace('_', "-");
    LOTES.iter().find(|l| l.nome == n).map(|l| l.candidatos)
}

/// Todos os candidatos dos lotes, na ordem dos lotes.
pub(crate) fn candidatos() -> impl Iterator<Item = &'static Candidato> {
    LOTES.iter().flat_map(|l| l.candidatos.iter())
}

#[cfg(test)]
mod tests;

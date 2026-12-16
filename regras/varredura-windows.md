# Varredura do Windows (busca aberta, fase E4)

> **Registro histórico.** O laboratório que gerava este documento foi removido
> em 16/12/2026. A régua vigente está em [`README.md`](README.md#princípios) e
> em [`direcao.md`](direcao.md). O veredito vigente de cada linha está na
> [retriagem pela régua nova](#retriagem-pela-régua-nova-16122026).

Registro da busca aberta por ajustes do Windows (PRD `maximizar-experiencia-jogo`
§7.E4): uma linha por ajuste considerado, com o desfecho. Mantido à mão. As
passadas só leram o registro (`reg query`) e as fontes; nada foi gravado no
Windows. O resumo fica em [`candidatos-sistema.md`](candidatos-sistema.md).

- **Ciclo:** 04/12/2026, duas passadas independentes (ver "Passadas").
- **Windows:** 11 Pro 26H2, build 26300.10075.
- **Máquina de medição:** RTX 2060 SUPER (uma GPU; CPU sem gráfico integrado),
  driver 621.40, 1920×1080 a 240 Hz.
- **AtlasOS conferido:** repositório `Atlas-OS/Atlas`, `main` em
  `b0b090c5ebb2b8c123bada1ebabd5adc829b03d1` (01/12/2026) e tag `v0.6.2`
  (`806da0c056713b81cab09d33882e35ff58cbf25d`, 27/11/2026), com o mesmo
  manifesto de ajustes padrão. A máquina de medição roda a v0.6.1.
- **Simuladores (W3):** `nvt-sim` em janela sem borda, `FLIP_DISCARD` com
  tearing (DX11, DX12, Vulkan; `--legado` = blt, só DX11), sem recursos de
  jogo do Windows (execução `20261203-211038`). `nvt-bevy`: DX12 sem borda em
  plano de overlay (PresentMon: *Hardware Composed: Independent Flip*), Vulkan
  em tela cheia exclusiva (*Hardware: Legacy Flip*). Nenhum dos dois chama
  `timeBeginPeriod`, `AvSetMmThreadCharacteristics`, `SetFullscreenState` ou
  `SetProcessInformation`, e a entrada é sintética ([R2]).
- **O que o app e o medidor gravam (W4):** DWORD ou item `nome=valor;` de um
  REG_SZ, em HKLM ou HKCU, com `{exe}` só dentro da chave e só nome de exe
  (`crates/nv-tuner/src/motor/sistema.rs`, `crates/nvt-medir/src/candidatos.rs`).
  Valor cujo nome é o caminho do exe (`Layers`, `UserGpuPreferences` por app)
  não cabe.
- **Estado da máquina que o Atlas atual não explica** (vale anotar na base de
  medição): `SystemResponsiveness = 0` (abaixo de 10 o Windows usa 20 [M1]),
  `NetworkThrottlingIndex = 0xFFFFFFFF`, Game DVR já desligado
  (`GameDVR_Enabled = 0`, `AppCaptureEnabled = 0`), VBS ligado (escolha feita
  na instalação) e plano de energia ativo Alto desempenho (o padrão do Windows
  11 é o Equilibrado; lido em 15/12/2026).

## Fontes

Todas acessadas em 04/12/2026, fora as com data própria. Nenhum valor do registro vem de fora delas.

| Ref | Fonte | URL |
|---|---|---|
| [M1] | Microsoft Learn, Multimedia Class Scheduler Service (2025-07-14) | https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service |
| [M2] | Microsoft Learn, `Win32_OperatingSystem` (`ForegroundApplicationBoost` ↔ `Win32PrioritySeparation`, `LargeSystemCache`) | https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-operatingsystem |
| [M3] | Microsoft Learn, Quality of Service (EcoQoS; primeiro plano com foco = QoS alto) (2025-07-14) | https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service |
| [M4] | Microsoft Learn, Policy CSP ADMX_Power (`PowerThrottlingTurnOff`) (2026-10-14) | https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-power |
| [M5] | Microsoft Learn, Policy CSP ApplicationManagement (`AllowGameDVR`) (2026-10-14) | https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-applicationmanagement |
| [M6] | Microsoft Support, Optimizations for windowed games in Windows 11 (2026-02-05) | https://support.microsoft.com/en-us/windows/optimizations-for-windowed-games-in-windows-11-3f006843-2c7e-4ed0-9a5e-f9389e535952 |
| [M7] | DirectX Developer Blog, OS Variable Refresh Rate (2019) | https://devblogs.microsoft.com/directx/os-variable-refresh-rate/ |
| [M8] | DirectX Developer Blog, Demystifying Full Screen Optimizations | https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/ |
| [M9] | DirectX Developer Blog, Hardware Accelerated GPU Scheduling | https://devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling/ |
| [M10] | Microsoft Learn, `timeBeginPeriod` | https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod |
| [M11] | Microsoft Learn, Enable memory integrity (2026-10-21) | https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity |
| [M12] | Microsoft Learn, Reference for Windows 11 and Windows 10 settings (2024-03-20) | https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common |
| [M13] | Microsoft Learn, `SystemParametersInfo` | https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfoa |
| [M14] | Microsoft Q&A (comunidade): `CpuPriorityClass` alta = 3, acima do normal = 6 | https://learn.microsoft.com/en-us/answers/questions/4362251/how-to-permanently-set-priority-processes-using-re |
| [M15] | Xbox Support, Game Mode | https://support.xbox.com/en-US/help/games-apps/game-setup-and-play/use-game-mode-gaming-on-pc |
| [M16] | Microsoft Learn, `PRIORITY_HINT` | https://learn.microsoft.com/en-us/windows/win32/api/winbase/ne-winbase-priority_hint |
| [M17] | Microsoft Support, KB4073119, mitigações de execução especulativa (acesso em 12/12/2026) | https://support.microsoft.com/help/4073119 |
| [M18] | Riot Games, requisitos de segurança do Vanguard (acesso em 12/12/2026) | https://support.riotgames.com/en-us/riot/performance/vanguard-security-requirements |
| [M19] | Microsoft Support, Options to optimize gaming performance in Windows 11 (06/10/2022 segundo [C3]). **Retirado:** em 15/12/2026 a URL responde 301 para a página inicial do suporte; frases só pela imprensa ([C3]–[C5]). Não conta como fonte oficial a favor ([retriagem](#a-fonte-da-microsoft-sobre-integridade-de-memória-e-vmp)) | https://support.microsoft.com/en-us/windows/options-to-optimize-gaming-performance-in-windows-11-a255f612-2949-4373-a566-ff6f3f474613 |
| [M20] | Microsoft Learn, `SetPriorityClass` (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setpriorityclass |
| [M21] | Microsoft Learn, Scheduling Priorities (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities |
| [M22] | Windows IT Pro Blog (Microsoft), Expanding memory integrity protection across Windows devices (01/09/2026; acesso em 15/12/2026) | https://techcommunity.microsoft.com/blog/windows-itpro-blog/expanding-memory-integrity-protection-across-windows-devices/4551984 |
| [N1] | NVIDIA KB 5157 (MPO, `OverlayTestMode = 5`, reiniciar) | https://nvidia.custhelp.com/app/answers/detail/a_id/5157/ |
| [N2] | NVIDIA GeForce News, DirectX 12 Ultimate Game Ready Driver Released (24/06/2020; acesso em 15/12/2026) | https://www.nvidia.com/en-us/geforce/news/directx-12-ultimate-game-ready-driver/ |
| [C1] | Gist (comunidade) sobre `PerfOptions`: `IoPriority` 0–2, `PagePriority` 1–5, `CpuPriorityClass = 4` (anotado em 04/12 como não honrado; a leitura de 15/12 não traz a ressalva) | https://gist.github.com/HelderMagalhaes/899766e74da8cd3923fd47c41c07b320 |
| [C2] | Dump Analysis (2008), `IoPriority`/`PagePriority` em dumps | https://www.dumpanalysis.org/blog/index.php/2008/01/27/io-and-memory-priority-in-vista/ |
| [C3] | The Verge (imprensa), Disabling these Windows 11 security features could improve gaming performance (06/10/2022; acesso em 15/12/2026): cita o artigo [M19] | https://www.theverge.com/2022/10/6/23390623/microsoft-windows-11-disable-security-features-improve-gaming-performance |
| [C4] | TechRadar (imprensa), Are you a gamer running Windows 11? Here's Microsoft's advice to speed up games (acesso em 15/12/2026): cita o artigo [M19] | https://www.techradar.com/news/are-you-a-gamer-running-windows-11-heres-microsofts-advice-to-speed-up-games |
| [C5] | gHacks (imprensa), Microsoft: Turn off security features to improve Windows 11 gaming performance (07/10/2022; acesso em 15/12/2026): cita o artigo [M19] | https://www.ghacks.net/2022/10/07/microsoft-turn-off-security-features-to-improve-windows-11-gaming-performance/ |
| [P1] | Microsoft, blog Windows Embedded, "Master Your Quantum" (2006): tabela dos valores e "does not require a restart" | https://learn.microsoft.com/en-us/archive/blogs/embedded/master-your-quantum |
| [P2] | Microsoft TechNet, Windows 2000 Registry Reference, `Win32PrioritySeparation` | https://learn.microsoft.com/en-us/previous-versions//cc976120(v=technet.10) |
| [P3] | GamingPCSetup (comunidade), Windows Kernel: vale na hora, conferido por depuração de kernel | https://djdallmann.github.io/GamingPCSetup/CONTENT/RESEARCH/WINKERNEL |
| [P4] | Microsoft Learn, DWM Registry Values (`OverlayMinFPS`) (2024-04-15) | https://learn.microsoft.com/en-us/windows/win32/dwm/registry-values |
| [P5] | Microsoft Q&A (comunidade), `GameDVR_EFSEFeatureFlags` | https://learn.microsoft.com/en-us/answers/a/7368116 |
| [P6] | Microsoft Learn, `D3DKMTSetProcessSchedulingPriorityClass` | https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/nf-d3dkmthk-d3dkmtsetprocessschedulingpriorityclass |
| [P7] | Microsoft Learn, Customize the Windows performance power slider | https://learn.microsoft.com/en-us/windows-hardware/customize/desktop/customize-power-slider |
| [P8] | Microsoft Support KB 2934123 (suspensão seletiva USB); Microsoft Learn, Selective suspend for HID over USB | https://support.microsoft.com/en-us/help/2934123 · https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/selective-suspend-for-hid-over-usb-devices |
| [P9] | Microsoft Support, Windows Gaming: Full screen experience (2025-10); Xbox Wire, modo Xbox no PC (2026-04-30) | https://support.microsoft.com/en-US/servicing/os/windows/docs/2025/10/windows-gaming-full-screen-experience · https://news.xbox.com/en-us/2026/04/30/xbox-mode-pc-windows-11/ |
| [P10] | Mark Russinovich, "Vista Multimedia Playback and Network Throughput" (origem de `NetworkThrottlingIndex`) | https://learn.microsoft.com/en-us/archive/blogs/markrussinovich/vista-multimedia-playback-and-network-throughput |
| [P11] | Microsoft KB Q102990 (1997), `MouseDataQueueSize` (padrão 100) | https://techshelps.github.io/MSDN/KB/Source/winnt/q102990.htm |
| [P12] | Microsoft Learn Training, Performance, capture, and system-level gaming features (2026-06-15) | https://learn.microsoft.com/en-us/training/modules/optimize-windows-gaming/4-performance-gaming-features |
| [P13] | Blur Busters (comunidade): 0x16 "smoothest", 0x28 "snappiest" | https://forums.blurbusters.com/viewtopic.php?p=95588 |
| [A1] | AtlasOS, manifesto dos ajustes padrão (`performance/disable-game-bar` fica desligado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/tweaks.manifest.psd1 |
| [A2] | AtlasOS, MMCSS (`SystemResponsiveness = 10`; "lower is clamped back to 20") | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/performance/config-mmcss.psd1 |
| [A3] | AtlasOS, `Win32PrioritySeparation = 0x26` ("matches … the Windows default") | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/performance/system/win32-priority-separation.psd1 |
| [A4] | AtlasOS, aceleração do mouse desligada | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/qol/disable-mouse-accel.psd1 |
| [A5] | AtlasOS, ajuste opcional FSO e Game Bar (padrão: "Enable FSO and Game Bar Support (default)") | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/General/FSOGameBar.psd1 |
| [A6] | AtlasOS, ajuste opcional de resolução do timer (padrão desligado; reinício recomendado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/General/TimerResolution.psd1 |
| [A7] | AtlasOS, ajuste de VBS (reinício recomendado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/Security/VbsState.psd1 |
| [A8] | AtlasOS, ajustes padrão: apps em segundo plano, Fault Tolerant Heap, divisão do svchost, efeitos visuais | https://github.com/Atlas-OS/Atlas/tree/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks (`performance/disable-background-apps.psd1`, `performance/disable-fth.psd1`, `performance/system/disable-service-host-split.psd1`, `qol/visual-effects.psd1`) |
| [A9] | AtlasOS, plano de energia próprio ("Allow Throttle States" desligado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Modules/Atlas.Hardware/Domain/Power.ps1 |
| [A10] | AtlasOS, ajuste opcional de mitigações de CPU (reinício recomendado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/Security/Mitigations.psd1 |
| [A11] | AtlasOS, ajuste opcional de CPU idle (padrão: idle ligado) | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/General/CpuIdle.psd1 |
| [A12] | AtlasOS, opções da instalação: "Turn off power saving" e "Turn off virtualisation-based security (VBS)" com `"default": true` | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/atlas.json |
| [A13] | AtlasOS, política de economia de energia ("The check box starts ticked on a new install") | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/docs/power-saving-policy.md |
| [A14] | AtlasOS, iluminação dinâmica desligada | https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/qol/disable-dynamic-lighting.psd1 |
| [R1] | Repositório: `crates/nvt-medir/src/candidatos.rs` (`game-mode-off`, `owg-on`, `prioridade-alta-jogo`, `prioridade-acima-normal-jogo`) e [`candidatos-sistema.md`](candidatos-sistema.md) | — |
| [R2] | Repositório: `crates/nvt-sim/src/janela.rs` (raw input com `RIDEV_INPUTSINK`; `SendInput` só de teclado) e busca em `crates/` sem `timeBeginPeriod`, `AvSetMmThreadCharacteristics`, `SetFullscreenState` nem `SetProcessInformation` | — |
| [R3] | Repositório: `crates/nvt-medir/src/promocao.rs` (`validar_declaradas`, `decidir`) e `crates/nvt-ambiente/src/regras.rs` (`sha_settings`, `sha_base`) | — |
| [S1] | MakeUseOf, Afam Onyimadu, um mês com o Windows Game Mode ligado e desligado (12/07/2026) (acesso em 15/12/2026) | https://www.makeuseof.com/i-tested-windows-game-mode-for-month-what-benchmarks-actually-showed/ |
| [S2] | XDA, Abhinav Raj, teste de vários "game modes" (18/11/2025) (acesso em 15/12/2026) | https://www.xda-developers.com/i-tested-multiple-pc-game-modes-heres-what-works-best/ |
| [S3] | MakeUseOf, Shaheer Khan, Game Mode desligado (01/08/2026) (acesso em 15/12/2026) | https://www.makeuseof.com/disabled-game-mode-gained-back-cpu-performance-didnt-know-lost/ |
| [S4] | Xbox Wire, Tips on Windows 10 and Game DVR optimization (14/10/2016) (acesso em 15/12/2026) | https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization |
| [S5] | GitHub, Win11Debloat, issue #784 (04/10/2026; relato não confirmado) (acesso em 15/12/2026) | https://github.com/Raphire/Win11Debloat/issues/784 |
| [S6] | DirectX Developer Blog, Updates in graphics and gaming (16/02/2022) (acesso em 15/12/2026) | https://devblogs.microsoft.com/directx/updates-in-graphics-and-gaming/ |
| [S7] | DirectX Developer Blog, prévia do Auto HDR no PC (17/03/2021) (acesso em 15/12/2026) | https://devblogs.microsoft.com/directx/auto-hdr-preview-for-pc-available-today/ |
| [S8] | NVIDIA, notas do driver RTX/Quadro 596.36 (28/04/2026) (acesso em 15/12/2026) | https://us.download.nvidia.com/Windows/Quadro_Certified/596.36/596.36-win10-win11-nvidia-rtx-quadro-release-notes.pdf |
| [S9] | NVIDIA, FrameView 2.0 Release Notes (11/09/2026) (acesso em 15/12/2026) | https://www.nvidia.com/en-us/geforce/technologies/frameview/release-notes/ |
| [S10] | Microsoft Learn, For best performance, use DXGI flip model (revisto em 15/04/2026) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model |
| [S11] | GitHub, Danil1ch, Windows 11 + CS2 Optimization Research (03/07/2026) (acesso em 15/12/2026) | https://github.com/Danil1ch/Windows-11-CS2-Optimization-Research |
| [S12] | GitHub, MPO-GPU-FIX, issue #26 (31/12/2025) (acesso em 15/12/2026) | https://github.com/RedDot-3ND7355/MPO-GPU-FIX/issues/26 |
| [S13] | GitHub, 9Erza, CS2 Optimization Guide & Performance Benchmarks (testes de 17 a 22/04/2026) (acesso em 15/12/2026) | https://github.com/9Erza/CS2-Optimization-Guide |
| [S14] | Microsoft Learn, MEMORY_PRIORITY_INFORMATION (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/ns-processthreadsapi-memory_priority_information |
| [S15] | MakeUseOf, Suman Biswas, ajustes de rede do Windows (30/10/2026) (acesso em 15/12/2026) | https://www.makeuseof.com/i-tested-the-windows-network-tweaks-gamers-swear-by-and-only-one-lowered-my-ping/ |
| [S16] | GitHub, plankeeee, Better Timer Resolution (gráfico de 09/07/2024) (acesso em 15/12/2026) | https://github.com/plankeeee/BetterTimerResolution |
| [S17] | Microsoft Learn, Taking Advantage of High-Definition Mouse Movement (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/dxtecharts/taking-advantage-of-high-dpi-mouse-movement |
| [S18] | Microsoft Learn, Kernel-mode Hardware-enforced Stack Protection (30/10/2024) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-server/security/kernel-mode-hardware-stack-protection |
| [S19] | Microsoft Support, Notifications and Do Not Disturb in Windows (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows |
| [S20] | note.com, 最適化おじさん(K), ajustes medidos (11/05/2025; sem hardware nem método) (acesso em 15/12/2026) | https://note.com/legit_raven3477/n/n783b446da975 |
| [S21] | Microsoft Support, Windows background apps and your privacy (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/privacy/windows-background-apps-and-your-privacy |
| [S22] | Microsoft Learn, Fault Tolerant Heap (Windows 7; revisto em 31/05/2018) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/win7appqual/fault-tolerant-heap |
| [S23] | Tom's Hardware, Jarred Walton, desempenho do NVIDIA App (16/12/2024) (acesso em 15/12/2026) | https://www.tomshardware.com/pc-components/gpus/we-tested-nvidia-app-performance-problems-games-run-up-to-15-percent-slower-with-the-app |
| [S24] | NVIDIA, destaques das versões do NVIDIA App (11.0.1) (acesso em 15/12/2026) | https://www.nvidia.com/en-eu/software/nvidia-app/release-highlights/ |
| [S25] | Digital Trends, Jacob Roach, desempenho do NVIDIA App (16/12/2024) (acesso em 15/12/2026) | https://www.digitaltrends.com/computing/nvidia-app-performance-loss-tested/ |
| [S26] | VideoCardz, reproduz a TechSpot sobre o NVIDIA App (29/06/2026) (acesso em 15/12/2026) | https://videocardz.com/newz/nvidia-app-has-no-measurable-fps-impact-but-filters-can-reduce-performance-by-up-to-10 |
| [S27] | TechPowerUp, análise do Ryzen 9 9950X3D2 (09/06/2026) (acesso em 15/12/2026) | https://www.techpowerup.com/review/amd-ryzen-9-9950x3d2-dual-edition/28.html |
| [S28] | RigPolice, Vadim Cheban, estacionamento de núcleos (21/07/2026, atualizado em 29/11/2026) (acesso em 15/12/2026) | https://rigpolice.com/system/articles/disable-cpu-core-parking/ |
| [S29] | HexHardware, Anshul Rana, C-states desligados (17/11/2026) (acesso em 15/12/2026) | https://hexhardware.com/i-tried-disabling-cpu-c-states-for-gaming-heres-what-happened/ |
| [S30] | Microsoft Learn, IDLEDISABLE (09/11/2015) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/previous-versions/mt422913(v=vs.85) |
| [S31] | Microsoft Learn, BCDEdit /set (29/04/2024) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/bcdedit--set |
| [S32] | Fórum da Blizzard, `UseLargePages` no WoW (03/02/2024; relato) (acesso em 15/12/2026) | https://us.forums.blizzard.com/en/wow/t/disable-large-pages-uselargepages-for-wow-classic-era-possibly-other-versions/1779964 |
| [S33] | Riot Games, erro VAN9002: o Vanguard exige o Control Flow Guard (acesso em 15/12/2026) | https://support.riotgames.com/en-us/riot/client/error-van-9002 |
| [S34] | GitHub, KytyPS5, issue 240 (29/10/2026) (acesso em 15/12/2026) | https://github.com/chenxiao07/KytyPS5/issues/240 |
| [S35] | Microsoft Support, proteção contra vírus e ameaças (aviso sobre exclusões) (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/security/threat-malware-protection/virus-and-threat-protection-in-the-windows-security-app |
| [S36] | RigPolice, Vadim Cheban, modo MSI (24/11/2026) (acesso em 15/12/2026) | https://rigpolice.com/system/articles/enable-msi-mode/ |
| [S37] | Windows Latest, SysMain desligado em dois PCs (26/10/2026) (acesso em 15/12/2026) | https://www.windowslatest.com/2026/10/26/everyone-says-disabling-sysmain-speeds-up-windows-11-so-i-benchmarked-it-on-two-pcs-k4l9/ |
| [S38] | Microsoft Learn, separação dos serviços do svchost (24/02/2023) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/application-management/svchost-service-refactoring |
| [S39] | AtlasOS, script da divisão do svchost (`disable-service-host-split.ps1`) (acesso em 15/12/2026) | https://raw.githubusercontent.com/Atlas-OS/Atlas/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/performance/system/disable-service-host-split.ps1 |
| [S40] | GitHub, cs2kitchen, `Win32PrioritySeparation` no CS2 (capturas de 15/12/2025) (acesso em 15/12/2026) | https://github.com/cs2kitchen/win32separation |
| [S41] | TechPowerUp, análise do Ryzen 9 7950X3D (27/02/2023) (acesso em 15/12/2026) | https://www.techpowerup.com/review/amd-ryzen-9-7950x3d/29.html |
| [S42] | Microsoft Learn, `IDXGIDevice::SetGPUThreadPriority` (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgidevice-setgputhreadpriority |
| [S43] | Microsoft Support, Change the power mode for your Windows PC (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/experience/change-the-power-mode-for-your-windows-pc |
| [S44] | Caseking, números do teste do modo Xbox do Ancient Gameplays (15/05/2026) (acesso em 15/12/2026) | https://www.caseking.de/blog/mehr-fps-im-xbox-mode |
| [S45] | MakeUseOf, Shaheer Khan, modo Xbox em tela cheia (04/07/2026) (acesso em 15/12/2026) | https://www.makeuseof.com/i-thought-xbox-fullscreen-mode-was-a-gimmick-then-i-saw-the-fps-gains/ |
| [S46] | MundoWin, reproduz o teste do modo Xbox do NJ Tech (14/05/2026) (acesso em 15/12/2026) | https://mundowin.com/en/Xbox-mode-on-Windows-11:-how-it-really-works-and-what-changes-when-playing-on-PC/ |
| [S47] | Windows Developer Blog, limite de raw input em segundo plano (26/05/2023) (acesso em 15/12/2026) | https://blogs.windows.com/windowsdeveloper/2023/05/26/delivering-delightful-performance-for-more-than-one-billion-users-worldwide/ |
| [S48] | Microsoft Learn, USB selective suspend (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-selective-suspend |
| [S49] | Microsoft Support, Control Dynamic Lighting devices in Windows (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/hardware/input-devices/control-dynamic-lighting-devices-in-windows |
| [S50] | Microsoft Learn, `SetProcessInformation` (01/07/2025) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation |
| [S51] | Microsoft Learn, TDR registry keys (07/11/2025) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/drivers/display/tdr-registry-keys |
| [S52] | Microsoft Learn, Debugging tips for WDDM drivers (26/03/2025) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/drivers/display/debugging-tips-for-wddm-drivers |
| [S53] | Microsoft Learn, Introduction to threaded DPCs (25/03/2025) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/introduction-to-threaded-dpcs |
| [S54] | Microsoft Learn, `DwmEnableMMCSS` (14/08/2024) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmenablemmcss |
| [S55] | Microsoft Learn, `TcpAckFrequency` (12/02/2026) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/registry-entry-control-tcp-acknowledgment-behavior |
| [S56] | Microsoft Learn, Policy CSP Defender (14/10/2026) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-defender |
| [S57] | Microsoft Learn, `Disable-MMAgent` (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/powershell/module/mmagent/disable-mmagent?view=windowsserver2025-ps |
| [S58] | GitHub, horizon-rust/horizon, PR #4058, segment heap (29/10/2026) (acesso em 15/12/2026) | https://github.com/horizon-rust/horizon/pull/4058 |
| [S59] | Microsoft Learn (arquivo), `KeyboardDelay` e `KeyboardSpeed` (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc978658(v=technet.10) · https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc978659(v=technet.10) |
| [S60] | Microsoft Learn (arquivo), `ForegroundLockTimeout` (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc957208(v=technet.10) |
| [S61] | Microsoft Learn, Energy Saver (24/06/2024) (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/energy-saver |
| [S62] | Microsoft Support, Change the refresh rate on your monitor (11/03/2026) (acesso em 15/12/2026) | https://support.microsoft.com/en-us/windows/hardware/display-graphics/change-the-refresh-rate-on-your-monitor-in-windows |
| [S63] | Microsoft Learn, Policy CSP ADMX_MicrosoftDefenderAntivirus (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-microsoftdefenderantivirus |
| [S64] | Microsoft Learn, instalação manual do WSL (acesso em 15/12/2026) | https://learn.microsoft.com/en-us/windows/wsl/install-manual |

## Filtros

Aplicados na ordem. Cada desfecho cita o filtro decisivo; outros filtros que
também eliminam o ajuste aparecem entre parênteses.

| W | Filtro | Desfecho |
|---|---|---|
| W0 | sem fonte identificável do valor (**trava**: nada de valor inventado) | descartado |
| W1 | exige reinício ou logoff (MPO, resolução global do timer…) | descartado, fora as linhas reabertas para o `nvt-medir reinicio` |
| W2 | o AtlasOS já aplica (no padrão ou numa opção da instalação marcada por padrão) | descartado |
| W3 | inalcançável pelo `nvt-sim`/`nvt-bevy` (Game Mode e OWG sem jogo real) | não alcançado |
| W4 | alvo que não é DWORD nem item de REG_SZ (plano de energia, serviço, tarefa, BCD, arquivo, API, nome de valor = caminho) | descartado (alvo novo) |
| W5 | energia ou clock com efeito fora do jogo | medido só na forma por exe, se existir; a forma global fica `consultar` |
| W6 | conflita com regra ativa ou com a trava (V-Sync, limitadores) | descartado |
| W7 | anticheat (arquivo do jogo, injeção) ou decisão por modelo de hardware | descartado |
| W8 | já medido neste ciclo (candidatos anteriores ao ciclo voltam a lote) | já medido |

## Contagens

| Desfecho | Linhas |
|---|---|
| já medido (W8, fase D) | 2 |
| já medido com reinício (W1 reaberto) | 1 |
| barrada por piora medida (pesquisa de 15/12) | 2 |
| não passa na régua de pesquisa (pesquisa de 15/12) | 3 |
| fora de vez (regra de anticheat) | 2 |
| consultar | 0 |
| não alcançado (W3) | 15 |
| descartado: W0 | 21 |
| descartado: W1 | 8 |
| descartado: W2 | 8 |
| descartado: W4 | 24 |
| descartado: W6 | 1 |
| descartado: W7 | 2 |
| **Total** | **89** |

"Barrada", "não passa" e "fora de vez" são desfechos de 15/12/2026: não vêm dos
filtros W, e sim da [régua de pesquisa](#retriagem-pela-régua-de-pesquisa-15122026)
e da [regra de anticheat](README.md#princípios). Só mudou o Desfecho das
linhas 1, 32, 33, 35, 44, 55 e 56; as outras guardam o do ciclo, e o veredito
da pesquisa para elas está na retriagem.

Nenhuma linha tem W5 como filtro decisivo; ele aparece como filtro adicional
nas linhas 19, 20, 30, 44, 45, 64, 73, 85 e 86. A linha 89 (VMP) entrou em
15/12/2026, na [retriagem](#retriagem-pela-régua-de-15122026): as 88
primeiras são as do ciclo de 04/12/2026.

## Passadas

- **Reabertura** (12/12/2026, linhas 16, 32, 33 e 35). Descartadas por exigir
  reinício, sem medição; agora o `nvt-medir reinicio` mede entre boots. Fontes
  novas [M17] e [M18]. A linha 16 foi medida no mesmo dia (`hags-1`, campanha
  `20261212-151048`), sem promoção; ligar o HAGS virou a regra `hags-ligado`
  por decisão do dono. As outras três não foram medidas: a campanha foi
  cancelada em 15/12/2026, as linhas 32 e 33 saíram de vez e a 35 não passou na
  régua de pesquisa.
- **Busca aberta 1** (linhas 1–54). Fontes [M1]–[M16], [N1], [C1], [C2],
  [A1]–[A11]. Cobriu os recursos de jogo do Windows (Modo de Jogo, Game Bar e
  DVR, FSO, OWG, VRR, Auto HDR, preferência de GPU), agendamento de GPU e MPO,
  power throttling, prioridade de CPU, E/S e memória por exe (IFEO
  `PerfOptions`), MMCSS, `Win32PrioritySeparation` no valor padrão, timer,
  VBS/HVCI e mitigações, notificações, efeitos visuais, mouse, serviços e
  alvos fora do registro (plano de energia, BCD, pacotes, Defender). Achou um
  candidato, `prioridade-acima-normal-jogo` (linha 22), medido na fase D sem
  efeito.
- **Busca aberta 2** (linhas 55–88; refutação da 1). Fontes novas [P1]–[P13],
  [A12]–[A14], [R2]. Cobriu o que a 1 deixou de fora: valores de
  `Win32PrioritySeparation` diferentes de 0x26, DWM (`OverlayMinFPS`),
  `GameConfigStore` (FSE aprimorado, "lembrar que é um jogo", perfil do Modo
  de Jogo), APIs de prioridade de GPU e de timer por processo, modo de
  energia por sobreposição, modo Xbox, raw input em segundo plano,
  suspensão seletiva USB/HID, iluminação dinâmica, TDR, preempção, timers e
  DPC do kernel, tolerância de latência, chaves do driver NVIDIA, MMCSS não
  documentado e do DWM, rede, Defender, compressão de memória, IFEO além de
  `PerfOptions`, teclado e DRR. [P12] não lista nenhum recurso de desempenho
  além de Modo de Jogo, Auto HDR, Windows Sonic e Game Bar. Achou um ajuste
  alcançável: `Win32PrioritySeparation` ≠ 0x26 (linhas 55 e 56), que a 1
  descartara por engano como "o AtlasOS já aplica".
- **Correções da 2 aplicadas às linhas da 1:** 29 (o Atlas grava só o padrão
  0x26; os outros valores viraram as linhas 55 e 56); 26 (`SystemResponsiveness`
  abaixo de 10 volta a 20); 27 (`GPU Priority` e `SFIO Priority` não são
  usados; a garantia de `Clock Rate` saiu no Windows 7); 32, 33 e 44 (VBS e
  economia de energia são opções da instalação do Atlas marcadas por padrão,
  não ajustes opcionais); 28 e 47 (têm fonte Microsoft, [P10] e [P11]: o
  filtro passa de W0 a W1); 30 (também W3); 8 (falta `GameDVR_EFSEFeatureFlags`,
  linha 58). Nas linhas 1–7 e 14 o W3 depende do medidor: o Game Bar pode
  marcar qualquer exe como jogo (linha 59) e dar recursos de jogo ao
  simulador, mas a spec fixou "não alcançado sem jogo real"; reabrir exigiria
  marcar o exe pela interface e mudaria a base de todas as medições (fonte só
  de comunidade).
- **Fase D:** a linha 22 deixou de ser `pendente` e virou `já medido`; as
  linhas 1 e 11 confirmaram `não alcançado` no simulador (`game-mode-off`,
  `owg-on`).
- **Pesquisa de 15/12/2026** (86 linhas: todas menos 16, 32 e 33). Medições
  publicadas e fontes oficiais, pela
  [régua de pesquisa](#retriagem-pela-régua-de-pesquisa-15122026). Nenhuma
  passa; 1 e 44 barradas. Reavaliou as linhas que já existiam: não procurou
  ajustes novos.

**Lote W1 (decidido pela pesquisa de 15/12/2026: não precisa mais ser
medido).** As linhas 55 e 56 não passam na
[régua de pesquisa](#retriagem-pela-régua-de-pesquisa-15122026), e o
laboratório não é mais exigido. O lote segue no medidor: `win32ps-16` e
`win32ps-28`, HKLM `SYSTEM\CurrentControlSet\Control\PriorityControl` →
`Win32PrioritySeparation` (DWORD, global, cenário `livre`, com o simulador em
primeiro plano; valor atual 0x26). A chave não está em `CHAVES_PERMITIDAS`: uma
promoção passaria pelo E5. Riscos: o `checar` só relê o registro e não prova
que o kernel adotou o valor ([P3] usou depuração de kernel); o efeito vale para
todo processo em primeiro plano; a expectativa é baixa (com muitas threads
livres a expiração do quantum quase não troca a thread, e a prioridade de CPU
não mudou nada na fase D); [P1] trata do XP Embedded e não garante versões
futuras, e [P3] confere no Windows 10. Os valores intermediários da tabela de
[P1] (0x15, 0x14/0x25, 0x24, 0x18) ficam entre os dois extremos, não entraram
no lote e a pesquisa não os avaliou.

**Convergência.** A varredura converge quando o lote W1 estiver decidido
(linhas 55 e 56 com desfecho final) e uma passada nova pelas fontes não achar
ajuste alcançável. A primeira condição foi cumprida em 15/12/2026. A segunda
não: a pesquisa desse dia não procurou ajustes novos. O ciclo de 04/12 fechou
antes do lote W1, a pedido do usuário, com a medição parada no lote r do
driver; nada do lote foi gravado no Windows, e `Win32PrioritySeparation` segue
0x26. Quem quiser medir mesmo assim (opcional), num terminal de administrador
na raiz, com o FrameTune instalado desligado e fechado, o PC sem uso e
`estado` = nada aplicado:

```powershell
reg query HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl /v Win32PrioritySeparation
cargo run --release -p nvt-medir -- checar lote-w1 --sim bevy
cargo run --release -p nvt-medir -- auto lote-w1 --sim bevy
cargo run --release -p nvt-medir -- auto lote-w1 --apis dx11
cargo run --release -p nvt-medir -- decidir <execução bevy>:dx12,vulkan <execução nvt-sim>:dx11
cargo run --release -p nvt-medir -- estado
reg query HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl /v Win32PrioritySeparation
```

O valor lido no fim tem de ser igual ao do começo (0x26). Uma promoção sai do
`decidir` como `PROMOVER-WINDOWS` e entra à mão (E5: chave nova em
`CHAVES_PERMITIDAS`, `[[sistema]]` e regra).

## Retriagem pela régua de 15/12/2026

**Substituída no mesmo dia pela
[retriagem pela régua de pesquisa](#retriagem-pela-régua-de-pesquisa-15122026);
fica como histórico.**

Em 15/12/2026 o dono do projeto trocou a régua de entrada no app: a regra entra
por **(i)** fonte oficial (Microsoft, NVIDIA ou o fabricante do hardware)
dizendo que o ajuste ajuda em jogo, em desempenho, frametime ou latência, mais
medição no simulador sem piora pela regra de piora do projeto
([`candidatos-drs.md`](candidatos-drs.md#critério)), ou por **(ii)** ganho
medido e confirmado, o caminho de sempre. Documentação que só descreve o que o
ajuste faz não é fonte a favor, comunidade (fóruns, Blur Busters, AtlasOS,
gists, Microsoft Q&A de comunidade, imprensa) não é fonte oficial, e "não
alcançado" não conta como "sem piora". Só o critério de evidência muda, e vale
para trás: os outros princípios de [`README.md`](README.md#princípios) seguem
(energia ou clock fora do jogo vai para decisão humana, nada que o AtlasOS já
aplique, anticheat, V-Sync e limitadores), e todas as linhas do Registro foram
retriadas abaixo.

### A fonte da Microsoft sobre integridade de memória e VMP

**O artigo [M19] não pôde ser aberto.** Em 15/12/2026 a URL dele, as variantes
`support.microsoft.com/en-us/topic/a255f612-2949-4373-a566-ff6f3f474613` e
`support.microsoft.com/article/a255f612-2949-4373-a566-ff6f3f474613` e o
endereço `prod.support.services.microsoft.com/…` que o [C5] linka respondem
HTTP 301 para a página inicial do suporte (`/en-us`). Um GUID inexistente
responde 404 e outro artigo do mesmo suporte ([M6]) abre, então o servidor
conhece o artigo e não o entrega: só por isso não dá para saber se foi
retirado ou movido, e o dono o trata como retirado (decisão abaixo). Uma
leitura por agente de páginas só trouxe o menu do site. A API do Wayback
Machine informa uma cópia de 17/10/2025, mas a rede deste ambiente bloqueou o
acesso e o bloqueio não foi contornado. Sem a página, não há data do artigo (o
[C3], de 06/10/2022, diz que o documento saiu naquele dia) e nada abaixo está
conferido nela. O que segue é o que as três matérias reproduzem:

| Item | O que as matérias reproduzem (não conferido em [M19]) |
|---|---|
| Título | "Options to Optimize Gaming Performance in Windows 11" ([C5]) |
| (a) Integridade de memória (HVCI) | "As part of continued testing and feedback from users, Microsoft has seen that in some scenarios and some configurations of gaming devices there may be a performance impact with Memory Integrity and VMP on." ([C4]; trechos iguais em [C3] e [C5]). Em português: em testes e retornos contínuos de usuários, a Microsoft viu que, em alguns cenários e algumas configurações de dispositivos de jogo, pode haver impacto de desempenho com a integridade de memória e a VMP ligadas. Caminho: Windows Security, Core Isolation, Memory Integrity ([C3], [C5]). |
| (b) VMP | A mesma frase, que trata as duas juntas, sem separar o efeito de cada uma. Caminho: "Turn Windows features on or off", desmarcar "Virtual Machine Platform"; pode pedir reinício ([C3], [C5]). |
| (c) VBS inteira ou só a integridade de memória | Nas três matérias o artigo cita só a integridade de memória e a VMP. Nenhuma menciona a VBS inteira. |
| (d) Mitigações de CPU | Nenhuma das três matérias menciona mitigações de CPU, Spectre ou Meltdown. |
| (e) Ressalva de segurança | "Gamers who want to prioritize performance have the option to turn off these features while gaming and turn them back on when finished playing. However, if turned off, the device may be vulnerable to threats." ([C4], [C3]). Em português: quem quer priorizar o desempenho pode desligar esses recursos enquanto joga e religá-los ao terminar, mas, desligados, o dispositivo pode ficar vulnerável a ameaças. O [C3] traz ainda "Our recommendation remains that for the best protection people keep features on" ("a recomendação segue sendo manter os recursos ligados para a melhor proteção"), sem separar se é do artigo ou de uma declaração de Pavan Davuluri, da Microsoft. |

**O que isso vale pela régua: nada a favor.** Decisão do dono (15/12/2026):
[M19] não conta como fonte oficial a favor, porque foi retirado pelo autor, é
contrariado por [M22] (em 01/09/2026 a Microsoft anunciou que vai ligar a
integridade de memória e a VBS por atualização, respeitando quem já desligou)
e recomendava desligar só durante o jogo, junto com a VMP, e religar ao
terminar, enquanto o `hvci-0` desliga só a HVCI e de forma permanente. Por
isso o `hvci-0`, como o `vbs-0` e o `mitigacoes-cpu-0`, só entra pelo caminho
(ii), ganho medido e confirmado. A tabela acima fica como registro do que a
imprensa reproduz; não é preciso conferir as frases em [M19].

Fontes oficiais lidas em 15/12/2026 que tocam no assunto, e por que não
bastam:

| Fonte | Frase | Por que não é fonte a favor |
|---|---|---|
| [M11] (na leitura, "Last updated on 2026-11-17") | "Older processors rely on an emulation of these features, called Restricted User Mode, and will have a bigger impact on performance." (processadores mais antigos usam uma emulação e têm impacto maior no desempenho) | Descreve o custo da integridade de memória em CPU antiga, em geral, sem falar de jogo nem de desligar. |
| [M22] | "Readiness signals include hardware capabilities, compatibility, and performance considerations." e "devices where memory integrity has already been disabled won't be automatically changed by this rollout." | Trata de ligar a integridade de memória (e a VBS, se desligada) por atualização de qualidade a partir de outubro de 2026, e respeita quem já desligou. Nada sobre jogo. Vale conferir o estado do PC antes de medir (`reinicio plano`). |
| [M17] | "In some cases, installing these updates will have a performance impact." e "By default, enabling mitigations that are off may affect device performance." | Fala de desempenho em geral ao ligar mitigações; não é de jogo nem diz que desligar ajuda. |

### Linhas já medidas sem piora (21 e 22) e a 16

| # | Ajuste | Medição | Fonte oficial a favor | Resultado |
|---|---|---|---|---|
| 21 | prioridade de CPU alta (IFEO `PerfOptions`) | `prioridade-alta-jogo`: sem efeito em DX11, DX12 e Vulkan (execuções `20261204-141558` e `20261204-143312`) | **Sem fonte oficial a favor.** [M20] descreve a classe ("Process that performs time-critical tasks that must be executed immediately") e avisa: "Use extreme care when using the high-priority class, because a high-priority class application can use nearly all available CPU time." [M21]: "Use HIGH_PRIORITY_CLASS with care." Nenhum texto oficial lido diz que subir a prioridade do jogo ajuda em desempenho, frametime ou latência; [M14] é Q&A de comunidade. | Continua fora: sem fonte (caminho i) e sem ganho medido (caminho ii). |
| 22 | prioridade de CPU acima do normal | `prioridade-acima-normal-jogo`: sem efeito; mesmas execuções | **Sem fonte oficial a favor.** [M20] só descreve `ABOVE_NORMAL_PRIORITY_CLASS` ("Process that has priority above NORMAL_PRIORITY_CLASS but below HIGH_PRIORITY_CLASS") e [M21] só avisa sobre a classe alta. | Continua fora, pelo mesmo motivo. |
| 16 | HAGS | `hags-1`: não é "sem piora" (o DX11 piora ao desligar, e a leitura ao contrário tem piora de estabilidade no DX12 e no Vulkan; [`candidatos-sistema.md`](candidatos-sistema.md#resultado-do-hags-1-12122026)) | A NVIDIA diz ([N2]): "This new feature can potentially improve performance and reduce latency by allowing the video card to directly manage its own memory." (pode melhorar o desempenho e reduzir a latência). A Microsoft diz ([M9]): "The transition should be transparent, and users should not notice any significant changes." | Fora do caso "sem piora": com piora medida o caminho (i) não se abre. `hags-ligado` segue como exceção por decisão do dono (12/12/2026); a régua nova nem a legitima nem a tira. |

A busca por fonte oficial a favor da prioridade de CPU foi só nas páginas da
Microsoft sobre classes de prioridade ([M20], [M21]) e numa busca no
`learn.microsoft.com` e no `support.microsoft.com`; não apareceu texto que
recomende prioridade alta ou acima do normal para jogos.

### As outras linhas, por grupo

Nenhuma delas muda de desfecho. A busca de fonte não foi refeita para cada
uma; onde a régua poderia mudar algo, está dito.

| Grupo | Linhas | O que a régua nova faz |
|---|---|---|
| não alcançado (W3, 16) | 1, 2, 3, 5, 6, 7, 8, 11, 14, 19, 27, 36, 38, 57, 78, 83 | Nada: "não alcançado" não é "sem piora", então nenhuma vira candidata, mesmo com fonte oficial a favor. A linha 11 (`owg-on`) tem uma: [M6] diz "Optimizations for windowed games improves gaming performance for DirectX 10 and DirectX 11 games running in windowed and borderless windowed modes. It transitions compatible games from the legacy blt-model presentation to the newer flip-model, reducing frame latency" (melhora o desempenho em jogos DX10 e DX11 em janela ou sem borda e reduz a latência de quadro). Mesmo assim fica "não alcançado": o simulador não promove a swap chain, e as otimizações já vêm ligadas neste Windows. Só passaria a candidata se um simulador a alcançasse. O texto do [M15] não pôde ser lido (a página só entregou o cabeçalho), e a linha 1 é não alcançada de qualquer modo. |
| descartado: W0 (21) | 4, 18, 23, 24, 25, 34, 58, 60, 61, 66, 71, 72, 73, 74, 75, 76, 77, 80, 81, 82, 84 | Nada: a trava continua (sem fonte do valor não se grava valor). A varredura de 04/12 já procurou fonte e não achou; a busca não foi refeita. |
| descartado: W1 (8) | 17, 28, 30, 47, 51, 53, 67, 70 | Nada: a régua não reabre W1; só os 4 candidatos com reinício desta rodada são medidos (decisão do dono). Nenhuma das 8 está registrada com fonte oficial dizendo que ajuda em jogo; as fontes delas ([N1], [P8], [P10], [P11], [M10], [M2]) não foram relidas hoje. |
| descartado: W2 (8) | 26, 29, 31, 39, 40, 41, 54, 68 | Nada: "nada que o AtlasOS já aplique" continua valendo. |
| descartado: W4 (24, mais a 89) | 9, 10, 12, 20, 37, 42, 43, 44, 45, 46, 48, 49, 50, 52, 59, 62, 63, 64, 65, 69, 79, 85, 86, 88 | Nada: o app não grava esses alvos (API, serviço, BCD, nome de valor = caminho). |
| descartado: W6 (1) e W7 (2) | 13; 15, 87 | Nada: V-Sync, limitadores e decisão por hardware são princípios, não critério de evidência. |
| pendente (lote W1, 2) | 55, 56 | Continuam pendentes. As fontes oficiais registradas ([P1], [P2], [M2]) só descrevem o parâmetro e [P3] e [P13] são comunidade; sem fonte oficial a favor, medidas sem piora elas só entrariam com ganho medido e confirmado (caminho ii). |
| reaberto (W1, 3) | 32, 33, 35 | Seguem a medir com reinício; o caminho de cada uma está na próxima tabela. |

### Linhas 32, 33 e 35: caminho de entrada

Ordem de medição desta rodada: `hvci-0`, `vbs-0`, `mitigacoes-cpu-0`. Proteções
do Windows (VBS, HVCI, mitigações de CPU) só entrarão no app como opção
desligada por padrão; isso é trabalho de outra fase. Os desfechos das três
linhas não mudam: seguem a medir com reinício. As três entram só pelo caminho
(ii), ganho medido e confirmado, cada uma com descoberta e confirmação em boots
novos (comandos em "Validade das medições antigas").

| # | Candidato | Caminho de entrada pela régua nova | Fonte |
|---|---|---|---|
| 33 | `hvci-0` | **Ganho medido e confirmado** (ii). Sem fonte oficial a favor: o dono decidiu em 15/12/2026 que [M19] não conta (retirado pelo autor, contrariado por [M22], e recomendava desligar só durante o jogo, junto com a VMP, enquanto o `hvci-0` desliga só a HVCI e de forma permanente), e [M11] e [M22] não bastam. A VMP é a linha 89 (W4). | [M19] (via [C3], [C4], [C5]; não conta); [M11]; [M22] |
| 32 | `vbs-0` | **Ganho medido e confirmado** (ii). Sem fonte oficial a favor: [M19], pelas matérias, não cita a VBS inteira. A integridade de memória roda sobre a VBS ([M11]: "running kernel mode code integrity within the isolated virtual environment of VBS"), então o `vbs-0` desliga a HVCI junto; por isso o `hvci-0` vem antes, e um ganho do `vbs-0` só vale como da VBS se passar do que o `hvci-0` mostrar. | [M11], [M19], [M22] |
| 35 | `mitigacoes-cpu-0` | **Ganho medido e confirmado** (ii). Sem fonte oficial a favor: [M17] só fala de impacto de desempenho em geral ao ligar mitigações, e [M19], pelas matérias, não cita mitigações. | [M17], [M19] |

### Validade das medições antigas

O `decidir` (`crates/nvt-medir/src/promocao.rs`, [R3]) compara a identidade
das regras de cada execução, o `sha_settings` e o `sha_base` do `meta.json`:
são o SHA-256 do texto inteiro de `regras/settings.toml` e `regras/base.toml`
na hora da medição, então qualquer mudança no texto, até numa `evidencia`,
muda o sha. Há duas travas:

- `validar_declaradas` recusa juntar execuções de sha diferente ("regras
  diferentes (sha)") e execução sem sha;
- com `--aplicar`, o `decidir` compara o sha de cada execução com o das regras
  da árvore e recusa se mudou ("as regras da árvore mudaram depois destas
  execuções: meça de novo; nada aplicado").

As execuções de 04/12/2026 (`20261204-141558` e `20261204-143312`, commit
`8911473`) têm `sha_base` `81559a4dd95c…` e `sha_settings` `90cb7a6e6b48…`.
Desde então `regras/base.toml` mudou em 12/12/2026, com a regra `hags-ligado`
(`d33dbe0`, que também mexeu em `settings.toml`) e o texto da evidência
(`5feef6b`), então os sha atuais são outros. A `hags-ligado` não entra na base
do `auto` ([`README.md`](README.md#medição)), então o estado aplicado na
medição é o mesmo, mas o `decidir` só compara o sha, não o efeito.

- **Linhas 21 e 22** (as únicas com medição antiga). O "sem efeito" de
  04/12/2026 segue como registro histórico, sob as regras daquela data, e as
  duas execuções ainda podem ser decididas juntas entre si (têm o mesmo sha).
  Mas **não servem** como "sem piora" para uma promoção: o `decidir --aplicar`
  as recusa, e elas não se juntam a execução nova. Como as linhas não viraram
  candidatas, não é preciso medir de novo. Se uma fonte oficial a favor
  aparecer, é preciso medir de novo com as regras atuais (não rodado), e,
  enquanto `regras/jogos.toml` tiver `cod.exe` e `Discovery.exe`, a promoção
  sairia como CONSULTAR (gatilho do IFEO). Na raiz, num terminal de
  administrador, com o PC sem uso e o FrameTune instalado desligado e fechado:

  ```powershell
  cargo run --release -p nvt-medir -- estado
  cargo run --release -p nvt-medir -- auto prioridade-alta-jogo --sim bevy
  cargo run --release -p nvt-medir -- auto prioridade-alta-jogo --apis dx11
  cargo run --release -p nvt-medir -- decidir <execução bevy>:dx12,vulkan <execução nvt-sim>:dx11
  ```

  e o mesmo para `prioridade-acima-normal-jogo`.
- **Linhas 32, 33 e 35.** Não têm medição antiga, e a campanha delas começa já
  com as regras atuais. A única campanha com reinício, `20261212-151048`
  (`hags-1`), é do HAGS, e o `reinicio confirmar` dela já recusa porque as
  regras mudaram ([`candidatos-sistema.md`](candidatos-sistema.md#resultado-do-hags-1-12122026)).
  Comandos (não rodados), do [`CONTRIBUTING.md`](https://github.com/luansilvadb/frametune/blob/62adbf8/CONTRIBUTING.md#medir):

  ```powershell
  cargo run --release -p nvt-medir -- reinicio plano
  cargo run --release -p nvt-medir -- reinicio iniciar hvci-0 --sozinho
  cargo run --release -p nvt-medir -- reinicio iniciar vbs-0 --sozinho
  cargo run --release -p nvt-medir -- reinicio iniciar mitigacoes-cpu-0 --sozinho
  ```

  A confirmação em boots novos depende do que a descoberta mostrar. Se o
  candidato melhorar sem piora, o próprio `iniciar` marca mais 4 boots de cada
  lado na mesma campanha. Se o original for o melhor, a confirmação é
  `reinicio confirmar <campanha> --sozinho`, com o nome da pasta da campanha em
  `local\medicao\reinicio\` (como no `hags-1`; o critério está em
  [`candidatos-drs.md`](candidatos-drs.md#com-reinício)).

### Resultado

**Linhas que viram candidatas pela régua nova: nenhuma.** As linhas 21 e 22
seguem fora (sem fonte oficial a favor e sem ganho medido), e as não
alcançadas seguem não alcançadas. Seguem a medir com reinício, já candidatas
desde 12/12/2026, as linhas 33 (`hvci-0`), 32 (`vbs-0`) e 35
(`mitigacoes-cpu-0`), nessa ordem, as três pelo caminho (ii), ganho medido e
confirmado. Nada em aberto sobre [M19]: o dono decidiu que ele não conta como
fonte oficial a favor, então a 33 não depende de conferir o texto dele.

## Retriagem pela régua de pesquisa (15/12/2026)

**Substituída em 16/12/2026 pela
[retriagem pela régua nova](#retriagem-pela-régua-nova-16122026); fica como
histórico.**

A régua ([`README.md`](README.md#princípios)) pede pelo menos 2 medições
publicadas, de testadores independentes, com FPS, frametime ou latência em
jogos reais, hardware e método, em Windows 11 e hardware recente. Uma medição
do mesmo nível com piora barra. Fonte oficial conta como uma fonte a mais e não
substitui as medições.

**Como foi feita.** As 86 linhas do Registro (todas menos a 16, HAGS, a 32,
VBS, e a 33, HVCI) foram divididas em 8 grupos, pesquisadas na web em
15/12/2026 e passaram por uma revisão independente. Os relatórios completos,
com as pistas que não contam, ficam em `local/pesquisa/windows-g1.md` a
`windows-g8.md` (fora do git).

**Resultado: nenhuma linha passa.** Duas ficam barradas por piora medida: a 1
(desligar o Modo de Jogo) e a 44 (plano de energia e estacionamento de
núcleos). As outras 84 não passam por evidência insuficiente.

**Nota da revisão (linha 65, modo Xbox).** O relatório do grupo 1 a marcou como
barrada. O teste usado para barrar (NJ Tech) não informa método nem resolução,
então não é medição do nível da régua: o veredito correto é **não passa**
(evidência insuficiente). As medições a favor também não descrevem o método.

Nos números, "a → b" é sem o ajuste → com o ajuste, e o par "x/y" é FPS médio /
1% low, salvo indicação.

| # | Ajuste | Veredito | Evidência principal |
|---|---|---|---|
| 1 | Modo de Jogo desligado | **barrada** (piora medida) | Ligado → desligado. MakeUseOf, 12/07/2026 [[S1]](https://www.makeuseof.com/i-tested-windows-game-mode-for-month-what-benchmarks-actually-showed/): i7-13700H, RTX 4060 Laptop, Windows 11 25H2, CapFrameX: Cyberpunk 2077 82,9/62,1 → 82,4/61,7; CS2 246,8/154,6 → 245,1/142,3; Forza Horizon 5 (Edge e Discord abertos) 96,1/71,5 → 94,6/48,2. XDA, 18/11/2025 [[S2]](https://www.xda-developers.com/i-tested-multiple-pc-game-modes-heres-what-works-best/): 7600X, RTX 4070 Ti Super, FPS médio no Fortnite 170 → 165 (o artigo não diz com todas as letras que a base era o modo desligado). Só um teste a favor de desligar, em 2 jogos (MakeUseOf, 01/08/2026 [[S3]](https://www.makeuseof.com/disabled-game-mode-gained-back-cpu-performance-didnt-know-lost/): 007 First Light 61,8/42,3 → 64,6/47,9). O padrão já é ligado |
| 2 | Game DVR | não passa | Nenhuma medição achada que conte. Xbox Wire, 14/10/2016 [[S4]](https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization) (Windows 10): com os ajustes recomendados, o Game DVR só roda quando acionado. Alerta que não é medição válida: relato no Win11Debloat, 04/10/2026 [[S5]](https://github.com/Raphire/Win11Debloat/issues/784), de 1% low zerado no GTA V, com este valor e outras mudanças juntas |
| 3 | Captura de apps | não passa | Nenhuma medição achada que conte (mesmas fontes da linha 2) |
| 4 | Gravação em segundo plano | não passa | Nenhuma medição achada. Xbox Wire, 14/10/2016 [[S4]](https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization): a gravação em segundo plano pesa fora das GPUs mais fortes e já vem desligada (Windows 10) |
| 5 | Política do Game DVR | não passa | Nenhuma medição achada. [M5] só descreve e diz que a política só é aplicada no Windows 10 |
| 6 | Presence writer do Game Bar | não passa | Nenhuma medição achada |
| 7 | Dicas e atalho do Game Bar | não passa | Nenhuma medição achada |
| 8 | FSO desligadas (global) | não passa | Nenhuma medição achada que conte. A Microsoft, 17/12/2019 [M8]: com FSO o desempenho é, em média, igual ou melhor que o da tela cheia exclusiva (a favor do padrão) |
| 9 | FSO desligadas por exe | não passa | Nenhuma medição achada que conte. [M8] ensina a desligar por jogo como solução de problema, sem dizer que ajuda em geral |
| 10 | FSO por `__COMPAT_LAYER` | não passa | Nenhuma medição achada |
| 11 | Otimizações para jogos em janela (OWG) | não passa | Nenhuma medição achada. Oficiais apontam ligado: [M6] (melhora o desempenho em DX10/11 em janela ou sem borda) e Microsoft, 16/02/2022 [[S6]](https://devblogs.microsoft.com/directx/updates-in-graphics-and-gaming/) (latência), sem números |
| 12 | OWG por app | não passa | Nenhuma medição achada. [M6] só documenta desligar por app |
| 13 | VRR do Windows para DX11 | não passa | Nenhuma medição achada. [M7] trata de compatibilidade, não de FPS ou latência |
| 14 | Auto HDR | não passa | Nenhuma medição achada. A Microsoft, 17/03/2021 [[S7]](https://devblogs.microsoft.com/directx/auto-hdr-preview-for-pc-available-today/), admite custo de GPU e não espera impacto grande |
| 15 | Preferência de GPU por app | não passa | Nenhuma medição achada. [M6] só descreve a escolha em PC com mais de uma GPU |
| 17 | MPO desligado (`OverlayTestMode`) | não passa | Nenhuma medição achada que isole o MPO. Oficiais apontam o ligado: NVIDIA, driver profissional de 28/04/2026 [[S8]](https://us.download.nvidia.com/Windows/Quadro_Certified/596.36/596.36-win10-win11-nvidia-rtx-quadro-release-notes.pdf) (MPO completo na Blackwell melhora desempenho e eficiência); sem MPO, o overlay pode aumentar a latência [[S9]](https://www.nvidia.com/en-us/geforce/technologies/frameview/release-notes/); flip model com MPO dá latência menor [[S10]](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model). [N1] não abriu (403). Pista que não isola: Danil1ch (GitHub), 03/07/2026 [[S11]](https://github.com/Danil1ch/Windows-11-CS2-Optimization-Research), 1% low no CS2 77,4 → 137,8 com várias mudanças juntas |
| 18 | MPO desligado (`DisableOverlays`) | não passa | Nenhuma medição achada. Sem fonte oficial para a chave; há relato, sem medição, de problema em jogo DX12 (MPO-GPU-FIX, 31/12/2025 [[S12]](https://github.com/RedDot-3ND7355/MPO-GPU-FIX/issues/26)). As oficiais da linha 17 valem aqui |
| 19 | Power throttling desligado (global) | não passa | Nenhuma medição achada. [M3]: a janela em foco já roda em QoS alto |
| 20 | Power throttling por processo | não passa | Nenhuma medição achada ([M3]) |
| 21 | Prioridade de CPU alta | não passa | 9Erza, testes de 04/2026 [[S13]](https://github.com/9Erza/CS2-Optimization-Guide): 7800X3D, RX 9070 XT, CS2, CapFrameX: média 900,7 → 902,6; 1% low 284,5 → 287,5, com a opção `-high` do jogo, não o IFEO; o autor não recomenda. Laboratório, 04/12: sem efeito. A Microsoft só avisa para usar com cuidado ([M20], [M21]) |
| 22 | Prioridade de CPU acima do normal | não passa | Nenhuma medição achada em jogo real. Laboratório, 04/12: sem efeito |
| 23 | Prioridade de CPU tempo real | não passa | Nenhuma medição achada. A Microsoft diz para quase nunca usar tempo real ([M21]) |
| 24 | Prioridade de E/S | não passa | Nenhuma medição achada. O padrão (normal) já é o teto documentado ([C1]) |
| 25 | Prioridade de página | não passa | Nenhuma medição achada. O padrão é o normal [[S14]](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/ns-processthreadsapi-memory_priority_information), também o maior nível documentado |
| 26 | MMCSS `SystemResponsiveness` | não passa | Nenhuma medição achada. [M1]: abaixo de 10 volta a 20 |
| 27 | MMCSS tarefa Games | não passa | Nenhuma medição achada. [M1]: `GPU Priority` e `SFIO Priority` não são usados |
| 28 | Network throttling | não passa | MakeUseOf, 30/10/2026 [[S15]](https://www.makeuseof.com/i-tested-the-windows-network-tweaks-gamers-swear-by-and-only-one-lowered-my-ping/): ping no Marvel Rivals de cerca de 110 → 80 ms (não conta: sem hardware nem método); sem diferença em Monster Hunter Wilds e Elden Ring Nightreign |
| 29 | `Win32PrioritySeparation = 0x26` | não passa | Nenhuma medição achada que conte. O padrão 2 dá o mesmo quantum ([P1]): não há o que ajustar |
| 30 | Resolução global do timer | não passa | Uma medição, fraca: plankeeee (GitHub), 09/07/2024 [[S16]](https://github.com/plankeeee/BetterTimerResolution): 5800X3D, RTX 3070, Windows 11 23H2, CS2: média 355,3 → 357,9; 1% low 186,6 → 198,9. Sem ferramenta nem número de execuções, e o "depois" parece juntar três mudanças |
| 31 | Aceleração do mouse desligada | não passa | Nenhuma medição achada. Jogo com raw input não sente a aceleração [[S17]](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/taking-advantage-of-high-dpi-mouse-movement) |
| 34 | Pilha imposta por hardware, proteção LSA | não passa | Nenhuma medição achada. A pilha imposta por hardware já vem desligada [[S18]](https://learn.microsoft.com/en-us/windows-server/security/kernel-mode-hardware-stack-protection) |
| 35 | Mitigações de CPU | não passa | Nenhuma medição achada em jogo no Windows 11 com CPU recente. [M17]: o 3/3 também desliga MDS, TAA, L1TF e SSBD |
| 36 | Notificações (toasts) | não passa | Nenhuma medição achada. O Não perturbe tem a condição automática "ao jogar" [[S19]](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows) |
| 37 | Não perturbe | não passa | Nenhuma medição achada ([[S19]](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows)) |
| 38 | Transparência | não passa | Nenhuma medição achada que conte. Pista [[S20]](https://note.com/legit_raven3477/n/n783b446da975): com as animações junto, +2% no 1% low, sem hardware, jogos nem método |
| 39 | Efeitos visuais e animações | não passa | Nenhuma medição achada que conte (mesma pista da linha 38). [M13] só descreve |
| 40 | Apps em segundo plano | não passa | Nenhuma medição achada. A opção do Windows não lista programas comuns de desktop [[S21]](https://support.microsoft.com/en-us/windows/privacy/windows-background-apps-and-your-privacy) |
| 41 | Fault Tolerant Heap | não passa | Nenhuma medição achada. Atua por programa, para evitar novas travadas [[S22]](https://learn.microsoft.com/en-us/windows/win32/win7appqual/fault-tolerant-heap) |
| 42 | Overlays de terceiros | não passa | Só o NVIDIA App tem medição. Tom's Hardware, 16/12/2024 [[S23]](https://www.tomshardware.com/pc-components/gpus/we-tested-nvidia-app-performance-problems-games-run-up-to-15-percent-slower-with-the-app): RTX 4060, 9800X3D, Windows 11 24H2, média de 5 jogos em 1080p médio, ao desligar os Filtros de Jogo: 87,0/64 → 92,5/69. O padrão já é desligado desde a 11.0.1 [[S24]](https://www.nvidia.com/en-eu/software/nvidia-app/release-highlights/); o outro teste com ganho (Digital Trends, 16/12/2024 [[S25]](https://www.digitaltrends.com/computing/nvidia-app-performance-loss-tested/)) não informa a versão do Windows; a TechSpot, via VideoCardz, 29/06/2026 [[S26]](https://videocardz.com/newz/nvidia-app-has-no-measurable-fps-impact-but-filters-can-reduce-performance-by-up-to-10), não achou custo no overlay. Steam, Discord e RTSS: nenhuma medição que conte |
| 43 | Overlay do Game Bar removido | não passa | Nenhuma medição achada da remoção. Em X3D de dois CCDs há risco: o TechPowerUp, 09/06/2026 [[S27]](https://www.techpowerup.com/review/amd-ryzen-9-9950x3d2-dual-edition/28.html), diz que no 9950X3D o Game Bar era crítico |
| 44 | Plano de energia e estacionamento | **barrada** (piora medida) | RigPolice, 29/11/2026 [[S28]](https://rigpolice.com/system/articles/disable-cpu-core-parking/): i9-14900F, RX 7800 XT, Windows 11 26H2, CS2, PresentMon, 18 boots. Núcleos mínimos em 100%: 723,8 → 719,6 FPS (p = 0,001); frametime do 1% low 3,95 → 3,96 ms (p = 0,003). 9Erza [[S13]](https://github.com/9Erza/CS2-Optimization-Guide), Equilibrado → Alto desempenho (média/1% low/0,1% low): 894,8/285,1/248,9 → 890,6/284,1/245,9. Nenhuma medição válida a favor |
| 45 | CPU idle desligado | não passa | HexHardware, 17/11/2026 [[S29]](https://hexhardware.com/i-tried-disabling-cpu-c-states-for-gaming-heres-what-happened/): i5-12600K, Windows 11, 3 jogos: média 142,6 → 143,1; 1% low 91,8 → 92,1. É outro ajuste: C-states na BIOS, não o `IDLEDISABLE` [[S30]](https://learn.microsoft.com/en-us/previous-versions/mt422913(v=vs.85)) |
| 46 | HPET / dynamic tick | não passa | Nenhuma medição achada que isole. A Microsoft: opção só para depuração [[S31]](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/bcdedit--set) |
| 47 | Fila de dados do mouse e do teclado | não passa | Nenhuma medição achada. [P11] só descreve (padrão 100) |
| 48 | Páginas grandes | não passa | Nenhuma medição achada. Há relato de jogo que não abre (fórum da Blizzard, 03/02/2024 [[S32]](https://us.forums.blizzard.com/en/wow/t/disable-large-pages-uselargepages-for-wow-classic-era-possibly-other-versions/1779964)) |
| 49 | Mitigações por exe (CFG etc.) | não passa | Nenhuma medição achada. O Riot Vanguard exige o CFG ligado [[S33]](https://support.riotgames.com/en-us/riot/client/error-van-9002) |
| 50 | Exclusão do Defender | não passa | Nenhuma medição achada que conte. Pista: KytyPS5 (GitHub), 29/10/2026 [[S34]](https://github.com/chenxiao07/KytyPS5/issues/240), emulador de PS5, p99 31,5 → 26 ms (um testador, hardware não informado). A Microsoft avisa que a exclusão pode deixar o PC vulnerável [[S35]](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/virus-and-threat-protection-in-the-windows-security-app) |
| 51 | Interrupções MSI / afinidade | não passa | RigPolice, 24/11/2026 [[S36]](https://rigpolice.com/system/articles/enable-msi-mode/): i9-14900F, RX 7800 XT, Windows 11 26H2, CS2, PresentMon, 12 boots por estado: frametime do 1% low de 3,92 ms no padrão, com o áudio da GPU em MSI e com a GPU forçada para linha (sem efeito). Afinidade: nenhuma medição |
| 52 | SysMain, indexação, Windows Search | não passa | Nenhuma medição achada em jogo. Fora de jogos há ganho e perda (Windows Latest, 26/10/2026 [[S37]](https://www.windowslatest.com/2026/10/26/everyone-says-disabling-sysmain-speeds-up-windows-11-so-i-benchmarked-it-on-two-pcs-k4l9/)) |
| 53 | Cache do sistema / kernel paginável | não passa | Nenhuma medição achada. [M2]: `LargeSystemCache` é obsoleto |
| 54 | Divisão do svchost | não passa | Nenhuma medição achada. A separação é automática com mais de 3,5 GB de RAM [[S38]](https://learn.microsoft.com/en-us/windows/application-management/svchost-service-refactoring); o Atlas usa outro valor [[S39]](https://raw.githubusercontent.com/Atlas-OS/Atlas/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/performance/system/disable-service-host-split.ps1) |
| 55 | `Win32PrioritySeparation = 0x16` | não passa | cs2kitchen, capturas de 15/12/2025 [[S40]](https://github.com/cs2kitchen/win32separation): 9800X3D, RTX 5070 Ti, Windows 11, CS2, CapFrameX, 5 execuções, `0x26` → `0x16`: média 793,9 → 789,1; 1% low 306,4 → 305,6 (sem efeito) |
| 56 | `Win32PrioritySeparation = 0x28` | não passa | Mesma fonte e PC da linha 55 [[S40]](https://github.com/cs2kitchen/win32separation), `0x26` → `0x28`: média 793,9 → 796,9; 1% low 306,4 → 306,1 (sem efeito) |
| 57 | `OverlayMinFPS = 0` | não passa | Nenhuma medição achada. [P4]: zero tira o FPS mínimo para usar plano de overlay; não desliga o MPO |
| 58 | Bits do FSE aprimorado | não passa | Nenhuma medição achada, nem fonte confiável de valor ([P5]) |
| 59 | "Lembrar que é um jogo" | não passa | Nenhuma medição achada do antes e depois. Em X3D de dois CCDs a detecção falhou em alguns jogos (TechPowerUp, 27/02/2023 [[S41]](https://www.techpowerup.com/review/amd-ryzen-9-7950x3d/29.html); medido pela opção da BIOS) |
| 60 | Perfil do Modo de Jogo | não passa | Nenhuma medição achada |
| 61 | GPU de alto desempenho padrão | não passa | Nenhuma medição achada |
| 62 | Prioridade de GPU por processo | não passa | Nenhuma medição achada. [P6] só descreve |
| 63 | Prioridade da thread de GPU | não passa | Nenhuma medição achada. A Microsoft avisa que o uso errado atrasa a renderização [[S42]](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgidevice-setgputhreadpriority) |
| 64 | Modo "Melhor desempenho" | não passa | Nenhuma medição achada em jogo. Microsoft: "Maximizes performance" [[S43]](https://support.microsoft.com/en-us/windows/experience/change-the-power-mode-for-your-windows-pc); o padrão é o Equilibrado |
| 65 | Modo Xbox (tela cheia) | não passa (ver a nota da revisão) | Ancient Gameplays (vídeo; números em [[S44]](https://www.caseking.de/blog/mehr-fps-im-xbox-mode), 15/05/2026): 9700X, RTX 4070 Ti Super, 1080p, área de trabalho → modo Xbox: RE Requiem 161,9/95,8 → 160,7/116,9. MakeUseOf, 04/07/2026 [[S45]](https://www.makeuseof.com/i-thought-xbox-fullscreen-mode-was-a-gimmick-then-i-saw-the-fps-gains/): 5600, RX 5600 XT, AC Mirage 62 → 70. NJ Tech [[S46]](https://mundowin.com/en/Xbox-mode-on-Windows-11:-how-it-really-works-and-what-changes-when-playing-on-PC/): 5600X, RX 7800 XT, Crimson Desert 101 → 98, CS2 588 → 572. Nenhum descreve o método. [P9]: o modo limita processos de fundo |
| 66 | Raw input em segundo plano | não passa | Nenhuma medição achada com números. O limite já é o padrão e é o estado bom [[S47]](https://blogs.windows.com/windowsdeveloper/2023/05/26/delivering-delightful-performance-for-more-than-one-billion-users-worldwide/) |
| 67 | Suspensão seletiva USB/HID | não passa | Nenhuma medição achada. Em HID já vem desligada ([P8]); para USB a Microsoft recomenda não desligar [[S48]](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-selective-suspend) |
| 68 | Iluminação dinâmica | não passa | Nenhuma medição achada. A Microsoft só descreve [[S49]](https://support.microsoft.com/en-us/windows/hardware/input-devices/control-dynamic-lighting-devices-in-windows) |
| 69 | Timer por processo | não passa | Nenhuma medição achada. O Windows 11 só ignora o pedido com a janela coberta ou oculta [[S50]](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation) |
| 70 | TDR | não passa | Nenhuma medição achada. A Microsoft diz que o usuário não deve mexer [[S51]](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/tdr-registry-keys) |
| 71 | Preempção da GPU | não passa | Nenhuma medição achada. É chave de depuração, ligada por padrão [[S52]](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/debugging-tips-for-wddm-drivers) |
| 72 | Timers e DPC do kernel | não passa | Nenhuma medição achada. DPC em thread já vem ligado [[S53]](https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/introduction-to-threaded-dpcs) |
| 73 | Tolerância de latência | não passa | Nenhuma medição achada, nem fonte do valor |
| 74 | Chaves do driver NVIDIA | não passa | Nenhuma medição achada |
| 75 | MMCSS não documentado | não passa | Nenhuma medição achada que conte. [M1] não cita esses valores |
| 76 | MMCSS das tarefas do DWM | não passa | Nenhuma medição achada. Por essa via, o DWM só entra no MMCSS se um processo pedir [[S54]](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmenablemmcss) |
| 77 | Nagle / ACK atrasado | não passa | MakeUseOf, 30/10/2026 [[S15]](https://www.makeuseof.com/i-tested-the-windows-network-tweaks-gamers-swear-by-and-only-one-lowered-my-ping/): sem melhora relevante, sem números (não conta). A Microsoft não recomenda mudar `TcpAckFrequency` sem estudo [[S55]](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/registry-entry-control-tcp-acknowledgment-behavior) |
| 78 | CPU da varredura do Defender | não passa | Nenhuma medição achada. Padrão 50, ignorado na varredura com o PC ocioso [[S56]](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-defender) |
| 79 | Compressão de memória | não passa | Nenhuma medição achada. A Microsoft só documenta o comando [[S57]](https://learn.microsoft.com/en-us/powershell/module/mmagent/disable-mmagent?view=windowsserver2025-ps) |
| 80 | Segment heap por exe | não passa | Uma medição: horizon-rust (GitHub, PR #4058), 29/10/2026 [[S58]](https://github.com/horizon-rust/horizon/pull/4058): i9-13900K, RTX 3090, Windows 11, cliente de Minecraft em Rust, Vulkan 1440p: média 94,63 → 138,43 FPS; p99 36,59 → 10,78 ms. Uma sessão por variante, pelo manifesto, não pelo IFEO |
| 81 | Threads do loader por exe | não passa | Nenhuma medição achada |
| 82 | `PerfOptions` em `dwm.exe` e `audiodg.exe` | não passa | Nenhuma medição achada |
| 83 | Atraso e repetição do teclado | não passa | Nenhuma medição achada. Os valores só tratam da tecla mantida [[S59]](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc978658(v=technet.10)) |
| 84 | Tempo de trava do primeiro plano | não passa | Nenhuma medição achada. Só controla quem toma o foco [[S60]](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc957208(v=technet.10)) |
| 85 | Índices do plano pelo registro | não passa | É o meio de gravar, não um ajuste. RigPolice [[S28]](https://rigpolice.com/system/articles/disable-cpu-core-parking/): EPP 0 sem efeito (723,8 → 723,4 FPS; 1% low 3,95 → 3,95 ms); o índice de estacionamento é o da linha 44 |
| 86 | Economia de energia (24H2) | não passa | Nenhuma medição achada. Na tomada já vem desligada [[S61]](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/energy-saver) |
| 87 | Taxa de atualização dinâmica (DRR) | não passa | Nenhuma medição achada. A Microsoft diz que pode limitar a taxa máxima de jogos sem VRR [[S62]](https://support.microsoft.com/en-us/windows/hardware/display-graphics/change-the-refresh-rate-on-your-monitor-in-windows) |
| 88 | Exclusões do Defender por política | não passa | Nenhuma medição achada. A política desliga a varredura dos caminhos [[S63]](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-microsoftdefenderantivirus) |
| 89 | Virtual Machine Platform | não passa | Nenhuma medição achada que isole a VMP. O WSL 2 exige o recurso [[S64]](https://learn.microsoft.com/en-us/windows/wsl/install-manual); [M19] segue fora do ar |

**Destaques.**

- **Linha 35 (mitigações de CPU).** Nenhuma medição em jogo no Windows 11 com
  CPU recente. O valor 3/3 também desliga MDS, TAA, L1TF e SSBD nas CPUs
  afetadas ([M17]).
- **Linhas 17 e 18 (MPO).** As fontes oficiais lidas apontam o MPO ligado, o
  padrão, como o estado bom.
- **Linha 30 (timer).** Uma medição só, e fraca.
- **Linha 80 (segment heap).** É o único ganho grande achado num ajuste isolado
  (+46% no FPS médio), mas é uma sessão só, num cliente de Minecraft em Rust,
  ligado pelo manifesto e não pela chave IFEO. Pode ser medido no laboratório,
  que é opcional.

**Páginas que não abriram** (nada delas entrou como número):

- **Grupo 1, recursos de jogo** (1–7, 43, 58–60, 65): windowsforum.com,
  support.xbox.com, elevenforum.com, digitrendz.blog, eteknix.com e os gráficos
  do TechPowerUp sobre o 9950X3D2.
- **Grupo 2, tela cheia e MPO** (8–15, 17, 18, 57, 61, 87): NVIDIA KB 5157
  ([N1]), Neowin e TechPowerUp sobre MPO, elevenforum, itechguides, toolify,
  Dell e tópicos do fórum GeForce.
- **Grupo 3, prioridades e heap** (21–25, 29, 48, 55, 56, 80–82): um artigo do
  note.com, xbitlabs, nexusmods, guru3d, overclock.net, o fórum da Bohemia,
  khorvie.tech e ponderworthy.com.
- **Grupo 4, MMCSS e rede** (26–28, 75–77): speedguide.net, guru3d,
  laptopjudge.com, windowsforum.com, mmo-champion.com e bluetracker.gg.
- **Grupo 5, energia** (19, 20, 44, 45, 64, 73, 85, 86): TechSpot, The FPS
  Review, windowsforum.com, fórum ROG, SilverPC, ofzenandcomputing,
  windowsnews.ai, os gráficos do Hardware Busters e uma página de suporte da
  Microsoft sobre economia de energia.
- **Grupo 6, timer, kernel e driver** (30, 46, 51, 62, 63, 69–72, 74): fórum
  Blur Busters, TechPowerUp (HPET), XbitLabs, um post no X e um tópico do
  overclock.net.
- **Grupo 7, segurança e memória** (34, 35, 41, 49, 50, 53, 54, 78, 79, 88,
  89): páginas da Intel, Phoronix, HotHardware, Guru3D, AnandTech, Zhihu,
  Windows Forum, LaptopJudge, sysgeek e [M19].
- **Grupo 8, interface e entrada** (31, 36–40, 42, 47, 52, 66–68, 83, 84):
  TechSpot, TechPowerUp, windowsforum, elevenforum e um artigo do XbitLabs.

**Limite:** os vídeos não foram assistidos. O que é de vídeo está citado pela
matéria que o reproduz.

## Retriagem pela régua nova (16/12/2026)

**Como foi feita.** As 86 linhas do Registro (todas menos a 16, HAGS, a 32,
VBS, e a 33, HVCI) foram divididas em 4 grupos e pesquisadas em 16/12/2026 pela
régua de [`direcao.md`](direcao.md), depois passaram por uma revisão e pela
[decisão 20](direcao.md#versão-0150) do dono:

- **A:** recursos de jogo, tela cheia e MPO (1–15, 17, 18, 43, 57–61, 65, 87);
- **B:** prioridades, heap, MMCSS e rede (21–29, 48, 55, 56, 75–77, 80–82);
- **C:** energia, timer, kernel e driver (19, 20, 30, 44–46, 51, 62–64, 69–74,
  85, 86);
- **D:** segurança, memória, interface e entrada (31, 34–42, 47, 49, 50, 52–54,
  66–68, 78, 79, 83, 84, 88, 89).

Nada foi medido e nada foi gravado no Windows. Os relatórios completos ficam em
`local/pesquisa/ambiente-a.md` a `ambiente-d.md` (fora do git); parte das
fontes foi reaproveitada de 15/12 sem reabrir. Os ajustes fora do Registro estão
em [`candidatos-ambiente.md`](candidatos-ambiente.md).

**Resultado: o Windows 11 atual já vem bem ajustado. Entra só a linha 11; o
resto que se aproveita é devolver padrões que fazem mal quando mudados.**

Substitui a [retriagem pela régua de
pesquisa](#retriagem-pela-régua-de-pesquisa-15122026) para essas linhas. A
coluna Desfecho do [Registro](#registro) não foi reescrita: o veredito vigente é
o da tabela abaixo.

| Veredito | O que o app faz | Linhas |
|---|---|---|
| **ENTRA** | aplica o ajuste | 1 |
| **DEVOLVE** | não aplica o ajuste; se o PC está no valor que faz mal, volta ao padrão | 10 |
| **NÃO MEXE** | neutro: não grava nem devolve | 5 |
| **NÃO ENTRA** | não passa na régua; não grava nada | 63 |
| **FORA** | não grava nem devolve: decisão do dono (4, 17, 18), não é ajuste do Windows, exige mexer no processo do jogo ou toca proteção que o anticheat exige | 7 |

Onde os relatórios e a tabela divergem, vale a tabela: eles propunham devolver o
padrão das linhas 4, 8, 17, 18, 19, 28, 29 e 66, e ligar a 64 com o vigia.

| # | Ajuste | Veredito | Motivo | Fonte principal |
|---|---|---|---|---|
| 1 | Modo de Jogo desligado | **DEVOLVE** | Desligar tem piora medida; o padrão é ligado | [MakeUseOf](https://www.makeuseof.com/i-tested-windows-game-mode-for-month-what-benchmarks-actually-showed/) |
| 2 | Game DVR | NÃO ENTRA | Sem gravação em segundo plano não há custo; desligar só tira a função | [Xbox Wire](https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization) |
| 3 | Captura de apps | NÃO ENTRA | Mesmo motivo da linha 2 | [Xbox Wire](https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization) |
| 4 | Gravação em segundo plano | FORA | É função do usuário (vem desligada) | [Xbox Wire](https://news.xbox.com/en-us/2016/10/14/tips-on-windows-10-and-game-dvr-optimization) |
| 5 | Política do Game DVR | NÃO ENTRA | A Microsoft diz que a política só vale no Windows 10 | [Microsoft](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-applicationmanagement) |
| 6 | Presence writer do Game Bar | NÃO ENTRA | Sem prova de efeito nem de benefício; a chave é do TrustedInstaller | nenhuma achada |
| 7 | Dicas e atalho do Game Bar | NÃO ENTRA | É interface, sem benefício | [Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11) |
| 8 | FSO desligadas (global) | NÃO MEXE | Neutro; os valores de fábrica não são documentados | [DirectX Blog](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/) |
| 9 | FSO desligadas por exe | NÃO ENTRA | É solução de problema por jogo, escolha do usuário | [DirectX Blog](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/) |
| 10 | FSO por `__COMPAT_LAYER` | NÃO ENTRA | Vale para todo processo, sem benefício | [AtlasOS](https://raw.githubusercontent.com/Atlas-OS/Atlas/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/General/FSOGameBar.psd1) (pista) |
| 11 | Otimizações para jogos em janela (OWG) | **ENTRA** (sempre ligado) | Troca blt por flip em DX10/11: menos latência, sem piora medida | [Microsoft](https://support.microsoft.com/en-us/windows/hardware/display-graphics/optimizations-for-windowed-games-in-windows-11) |
| 12 | OWG por app | NÃO ENTRA | A linha 11 cobre; sobrescrever apagaria exceção do usuário | [Microsoft](https://support.microsoft.com/en-us/windows/hardware/display-graphics/optimizations-for-windowed-games-in-windows-11) |
| 13 | VRR do Windows para DX11 | NÃO ENTRA | O app desliga o G-SYNC; é compatibilidade, não desempenho | [DirectX Blog](https://devblogs.microsoft.com/directx/os-variable-refresh-rate/) |
| 14 | Auto HDR | NÃO ENTRA | Muda a imagem, que fica com o jogador | [DirectX Blog](https://devblogs.microsoft.com/directx/auto-hdr-preview-for-pc-available-today/) |
| 15 | Preferência de GPU por app | NÃO ENTRA | Depende do hardware; sem fonte de ganho | nenhuma de ganho |
| 17 | MPO desligado (`OverlayTestMode`) | FORA | A NVIDIA publica a correção que o desliga para quem tem cintilação | [NVIDIA KB 5157](https://nvidia.custhelp.com/app/answers/detail/a_id/5157/) (403) |
| 18 | MPO desligado (`DisableOverlays`) | FORA | Mesmo caso da linha 17 | [MPO-GPU-FIX #26](https://github.com/RedDot-3ND7355/MPO-GPU-FIX/issues/26) (relato) |
| 19 | Power throttling desligado (global) | NÃO MEXE | Neutro: sem benefício nem piora medidos em jogo | [Microsoft](https://devblogs.microsoft.com/performance-diagnostics/reduce-process-interference-with-task-manager-efficiency-mode/) |
| 20 | Power throttling por processo | NÃO ENTRA | Uma fonte só, sem teste em jogo | [Microsoft](https://devblogs.microsoft.com/performance-diagnostics/reduce-process-interference-with-task-manager-efficiency-mode/) |
| 21 | Prioridade de CPU alta por exe | NÃO ENTRA | Ganhos dentro da margem | [9Erza](https://github.com/9Erza/CS2-Optimization-Guide) |
| 22 | Prioridade de CPU acima do normal | NÃO ENTRA | Nenhuma fonte de benefício em jogo | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities) |
| 23 | Prioridade de CPU tempo real | NÃO ENTRA | Sem benefício; a Microsoft diz para quase nunca usar | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities) |
| 24 | Prioridade de E/S por exe | NÃO ENTRA | O padrão (Normal) já é o teto que o IFEO aceita | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ne-winbase-priority_hint) |
| 25 | Prioridade de página por exe | NÃO ENTRA | O padrão (5) já é o maior nível documentado | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/ns-processthreadsapi-memory_priority_information) |
| 26 | MMCSS `SystemResponsiveness` | NÃO ENTRA | 0 vale 20; 10 não tem benefício mostrado | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service) |
| 27 | MMCSS tarefa `Games` | NÃO ENTRA | Sem uso conhecido da tarefa; `GPU Priority` e `SFIO Priority` não são lidos | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service) |
| 28 | `NetworkThrottlingIndex` | NÃO MEXE | Neutro: desligar não traz ganho mostrado em jogo | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/network/receive-side-throttle-in-ndis-6-20) |
| 29 | `Win32PrioritySeparation` | NÃO MEXE | Neutro: 2 e 38 são o padrão do cliente | [Microsoft](https://learn.microsoft.com/en-us/archive/blogs/embedded/master-your-quantum) |
| 30 | `GlobalTimerResolutionRequests` | NÃO ENTRA | Sem benefício provado em jogo, e vale para o sistema todo | [PC-Tuning](https://github.com/valleyofdoom/PC-Tuning/blob/main/docs/research.md) |
| 31 | Aceleração do mouse desligada | NÃO ENTRA | Nenhuma medição de ganho; consistência de mira não é critério da régua | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/taking-advantage-of-high-dpi-mouse-movement) |
| 34 | Pilha imposta por hardware no kernel; proteção LSA | NÃO ENTRA | Sem fonte de ganho; a pilha já vem desligada | [Microsoft](https://learn.microsoft.com/en-us/windows-server/security/kernel-mode-hardware-stack-protection) |
| 35 | Mitigações de CPU | NÃO ENTRA | Nenhuma fonte com ganho em jogo em CPU atual; reduz a segurança | [Microsoft KB4073119](https://support.microsoft.com/help/4073119) |
| 36 | Notificações (toasts) | NÃO ENTRA | Só fontes da Microsoft, sem número | [Microsoft](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows) |
| 37 | Não perturbe | NÃO ENTRA | O padrão já liga ao jogar | [Microsoft](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows) |
| 38 | Transparência | NÃO ENTRA | Só há dado de área de trabalho | [PC-Tuning](https://github.com/valleyofdoom/PC-Tuning) |
| 39 | Efeitos visuais e animações | NÃO ENTRA | Só dica genérica, sem jogo | [Microsoft](https://support.microsoft.com/en-us/windows/experience/performance-optimization/tips-to-improve-pc-performance-in-windows) |
| 40 | Apps em segundo plano | NÃO ENTRA | Efeito do valor não confirmado no Windows 11 | [Microsoft](https://support.microsoft.com/en-us/windows/privacy/windows-background-apps-and-your-privacy) |
| 41 | Fault Tolerant Heap desligado | NÃO ENTRA | Só age em programa que já travou; desligar tira a proteção | [Microsoft](https://learn.microsoft.com/en-us/previous-versions/windows/win32/win7appqual/fault-tolerant-heap) |
| 42 | Overlays de terceiros | FORA | Não é ajuste do Windows | [Tom's Hardware](https://www.tomshardware.com/pc-components/gpus/we-tested-nvidia-app-performance-problems-games-run-up-to-15-percent-slower-with-the-app) |
| 43 | Overlay do Game Bar removido | NÃO ENTRA | O Desfazer não reinstala o pacote; X3D de dois CCDs depende dele | [Notebookcheck](https://www.notebookcheck.net/AMD-Ryzen-9-9950X3D-Review-Ryzen-7-9800X3D-levels-of-gaming-performance-and-power-efficiency-for-50-markup-over-the-Ryzen-9-9950X.976049.0.html) |
| 44 | Plano de energia e estacionamento de núcleos | **DEVOLVE** | Estacionamento desligado perdeu FPS; o plano volta ao Equilibrado só em X3D de dois CCDs | [RigPolice](https://rigpolice.com/system/articles/disable-cpu-core-parking/); X3D: [Notebookcheck](https://www.notebookcheck.net/AMD-Ryzen-9-9950X3D-Review-Ryzen-7-9800X3D-levels-of-gaming-performance-and-power-efficiency-for-50-markup-over-the-Ryzen-9-9950X.976049.0.html) |
| 45 | CPU idle desligado | **DEVOLVE** | Sem benefício medido; mais calor e consumo, e pode tirar boost | [PC-Tuning](https://github.com/valleyofdoom/PC-Tuning) |
| 46 | HPET / dynamic tick | **DEVOLVE** | Opções só de depuração; forçar o HPET já custou FPS | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/bcdedit--set) |
| 47 | Fila de dados do mouse e do teclado | **DEVOLVE** | Reduzir não corta latência e pode descartar entrada | [KB Q102990](https://techshelps.github.io/MSDN/KB/Source/winnt/q102990.htm) (cópia) |
| 48 | Páginas grandes por exe | NÃO ENTRA | Sem fonte para jogo; há relato de jogo que não abre | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/load-image-using-large-pages-if-possible) |
| 49 | Mitigações por exe (CFG etc.) | FORA | O CFG é exigido pelo Vanguard; as outras não têm benefício | [Riot](https://support.riotgames.com/en-us/riot/client/error-van-9002) |
| 50 | Exclusão do Defender para o jogo | NÃO ENTRA | Só uma recomendação fraca; reduz a segurança | [Microsoft](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/virus-and-threat-protection-in-the-windows-security-app) |
| 51 | Interrupções MSI / afinidade | NÃO ENTRA | Teste sem efeito; forçar pode impedir o dispositivo de iniciar | [RigPolice](https://rigpolice.com/system/articles/enable-msi-mode/) |
| 52 | SysMain, indexação, Windows Search | NÃO ENTRA | Sem medição em jogo; o Modo de Jogo já pausa o indexador | [Windows Latest](https://www.windowslatest.com/2026/10/26/everyone-says-disabling-sysmain-speeds-up-windows-11-so-i-benchmarked-it-on-two-pcs-k4l9/) |
| 53 | `LargeSystemCache` / `DisablePagingExecutive` | NÃO ENTRA | Um é obsoleto; o outro só tem documento de 2003 | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-operatingsystem) |
| 54 | Divisão do svchost | NÃO ENTRA | Só muda memória e número de processos | [Microsoft](https://learn.microsoft.com/en-us/windows/application-management/svchost-service-refactoring) |
| 55 | `Win32PrioritySeparation = 0x16` | NÃO ENTRA | Sem efeito no único teste | [cs2kitchen](https://github.com/cs2kitchen/win32separation) |
| 56 | `Win32PrioritySeparation = 0x28` | NÃO ENTRA | Sem efeito no único teste | [cs2kitchen](https://github.com/cs2kitchen/win32separation) |
| 57 | `OverlayMinFPS = 0` | NÃO ENTRA | Não desliga o MPO nem ajuda jogo | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/dwm/registry-values) |
| 58 | Bits do FSE aprimorado | NÃO ENTRA | Bits sem documentação | [Microsoft Q&A](https://learn.microsoft.com/en-us/answers/a/7368116) (comunidade) |
| 59 | "Lembrar que é um jogo" | NÃO ENTRA | Quem grava é o Game Bar, num formato não documentado | [Notebookcheck](https://www.notebookcheck.net/AMD-Ryzen-9-9950X3D-Review-Ryzen-7-9800X3D-levels-of-gaming-performance-and-power-efficiency-for-50-markup-over-the-Ryzen-9-9950X.976049.0.html) |
| 60 | Perfil do Modo de Jogo | NÃO ENTRA | `REG_BINARY` sem formato; não há valor a gravar | nenhuma achada |
| 61 | GPU de alto desempenho padrão | NÃO ENTRA | Só com várias GPUs; identificador por máquina | nenhuma achada |
| 62 | Prioridade de GPU por processo | FORA | Exige mexer no processo do jogo | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/nf-d3dkmthk-d3dkmtsetprocessschedulingpriorityclass) |
| 63 | Prioridade da thread de GPU | FORA | Só o próprio jogo pode chamar (exigiria injeção) | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgidevice-setgputhreadpriority) |
| 64 | Modo de energia "Melhor desempenho" | NÃO ENTRA | Nenhum ganho medido em jogo | [MakeUseOf](https://www.makeuseof.com/windows-11-power-modes-battery-life-test/) |
| 65 | Modo Xbox (tela cheia) | NÃO ENTRA | Sem chave documentada; os testes se contradizem | [Microsoft](https://support.microsoft.com/en-US/servicing/os/windows/docs/2025/10/windows-gaming-full-screen-experience) |
| 66 | Limite de raw input em segundo plano | NÃO MEXE | Neutro; o limite já vem ligado | [Microsoft](https://blogs.windows.com/windowsdeveloper/2023/05/26/delivering-delightful-performance-for-more-than-one-billion-users-worldwide/) |
| 67 | Suspensão seletiva USB/HID | NÃO ENTRA | A Microsoft manda não desligar; HID já vem sem suspensão | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-selective-suspend) |
| 68 | Iluminação dinâmica | NÃO ENTRA | Nenhuma fonte de desempenho | [Microsoft](https://support.microsoft.com/en-us/windows/hardware/input-devices/control-dynamic-lighting-devices-in-windows) |
| 69 | Timer por processo | NÃO ENTRA | É mecanismo de um vigia, não ajuste; com o jogo na tela não muda nada | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation) |
| 70 | TDR | **DEVOLVE** (desligado ou abaixo do padrão) | A Microsoft diz para o usuário não mexer | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/tdr-registry-keys) |
| 71 | Preempção da GPU | **DEVOLVE** | Chave de depuração; o padrão é ligada | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/debugging-tips-for-wddm-drivers) |
| 72 | Timers e DPC do kernel | **DEVOLVE** (só `ThreadDpcEnable`) | As outras duas chaves não têm prova de leitura | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/introduction-to-threaded-dpcs) |
| 73 | Tolerância de latência e afins | NÃO ENTRA | Sem prova de que o Windows lê os valores | nenhuma achada |
| 74 | Chaves do driver NVIDIA no registro | NÃO ENTRA | Sem fonte oficial e sem benefício medido | [djdallmann](https://djdallmann.github.io/GamingPCSetup/CONTENT/RESEARCH/WINDRIVERS/) |
| 75 | MMCSS não documentado | NÃO ENTRA | `AlwaysOn` não existe no driver; o resto não tem benefício | [Noverse](https://noverse.dev/docs/win-config/system/mmcss-values/) |
| 76 | MMCSS das tarefas do DWM | NÃO ENTRA | Nenhum valor proposto com base | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmenablemmcss) |
| 77 | Nagle / ACK atrasado | NÃO ENTRA | `TCPNoDelay` não é lido; os jogos conferidos usam UDP | [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/registry-entry-control-tcp-acknowledgment-behavior) |
| 78 | CPU da varredura do Defender | NÃO ENTRA | A varredura agendada já espera o PC ocioso | [Microsoft](https://learn.microsoft.com/en-us/powershell/module/defender/set-mppreference?view=windowsserver2025-ps) |
| 79 | Compressão de memória | NÃO ENTRA | Sem medição | [Microsoft](https://learn.microsoft.com/en-us/powershell/module/mmagent/disable-mmagent?view=windowsserver2025-ps) |
| 80 | Segment heap por exe | NÃO ENTRA | Um só ganho em jogo; há pioras de CPU fora de jogos | [horizon-rust](https://github.com/horizon-rust/horizon/pull/4058) |
| 81 | `MaxLoaderThreads` por exe | NÃO ENTRA | Só atua no carregamento de DLLs | [Mozilla](https://bugzilla.mozilla.org/show_bug.cgi?id=1519368) |
| 82 | `PerfOptions` em `dwm.exe` e `audiodg.exe` | NÃO ENTRA | O `dwm` já roda em prioridade alta; o áudio usa MMCSS | [Noverse](https://noverse.dev/docs/win-config/system/mmcss-values/) |
| 83 | Atraso e repetição do teclado | NÃO ENTRA | Só muda a tecla mantida pressionada | [Microsoft](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc978658(v=technet.10)) |
| 84 | `ForegroundLockTimeout` | **DEVOLVE** | Zerado, deixa qualquer app tomar o foco | [Microsoft](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-2000-server/cc957208(v=technet.10)) |
| 85 | Índices do plano pelo registro | NÃO ENTRA | É um meio de gravar, não um ajuste | [RigPolice](https://rigpolice.com/system/articles/disable-cpu-core-parking/) |
| 86 | Economia de energia (24H2) | **DEVOLVE** (**pendente**) | Na tomada o padrão é desligada; sempre ligada, trava o Modo de energia. Não implementado: a Microsoft não documenta onde o botão "sempre ligada" é gravado | [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/energy-saver) |
| 87 | Taxa de atualização dinâmica (DRR) | NÃO ENTRA | Falta a segunda fonte independente | [Microsoft](https://support.microsoft.com/en-us/windows/hardware/display-graphics/change-the-refresh-rate-on-your-monitor-in-windows) |
| 88 | Exclusões do Defender por política | NÃO ENTRA | Mesmo caso da linha 50, por caminho pior | [Microsoft](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-microsoftdefenderantivirus) |
| 89 | Virtual Machine Platform desligada | NÃO ENTRA | Nada isola o efeito; quebra o WSL 2 | [Microsoft](https://learn.microsoft.com/en-us/windows/wsl/install-manual) |

### O que o dono decidiu

É a [decisão 20](direcao.md#versão-0150): o app só devolve o padrão onde o valor
mudado faz mal (piora medida ou risco documentado).

- **Devolve:** Modo de Jogo desligado; arquivo de paginação desligado; TRIM
  desligado; CPU idle desligado; estacionamento de núcleos desligado, e plano
  fora do Equilibrado em X3D de dois CCDs; opções de depuração (HPET forçado,
  dynamic tick, preempção da GPU, `ThreadDpc`, TDR desligado);
  `ForegroundLockTimeout` zerado; filas de mouse e teclado reduzidas; economia
  de energia sempre ligada. Arquivo de paginação e TRIM são
  [candidatos novos](candidatos-ambiente.md).
- **Não mexe** (neutros): `NetworkThrottlingIndex`, `Win32PrioritySeparation`,
  power throttling, FSO global, IPv6, autotuning de TCP e limite de raw input.
- **Fica fora:** MPO (a NVIDIA publica a correção que o desliga para quem tem
  cintilação) e gravação em segundo plano (função do usuário).

### Como devolver o padrão

O que os relatórios indicam para as linhas **DEVOLVE**. Não foi testado. O
Desfazer volta o valor que havia antes.

| # | Quando agir | O que fazer | Vale |
|---|---|---|---|
| 1 | `AutoGameModeEnabled` = 0 | gravar 1 em `HKCU\Software\Microsoft\GameBar` | no próximo jogo (reinício não documentado) |
| 44 | estacionamento desligado (`CPMINCORES` = 100) no Equilibrado | voltar o índice ao padrão do plano, que varia por CPU; não usar `powercfg /restoredefaultschemes`, que apaga os planos do usuário | na hora |
| 44 | X3D de dois CCDs com qualquer plano que não seja o Equilibrado, inclusive o do AtlasOS e os de fabricante ([decisão 22](direcao.md#versão-0150), 16/12/2026) | `powercfg /setactive 381b4222-f694-41f0-9685-ff5bb260df2e` | na hora |
| 45 | `IDLEDISABLE` = 1 | gravar 0 no plano, com `powercfg` | na hora |
| 46 | `useplatformclock`, `useplatformtick` ou `disabledynamictick` forçados no BCD | `bcdedit /deletevalue`; com BitLocker em perfil de validação personalizado, não mexer | após reiniciar |
| 47 | `MouseDataQueueSize` ou `KeyboardDataQueueSize` menor que 100 | gravar 100 em `Services\mouclass\Parameters` ou `Services\kbdclass\Parameters` | após reiniciar |
| 70 | `TdrLevel` menor que 3 (0 desliga), `TdrDelay` menor que 2 ou `TdrDdiDelay` menor que 5 | apagar o valor; um prazo maior que o padrão fica, porque há programa que pede | após reiniciar |
| 71 | `EnablePreemption` = 0 | apagar o valor em `GraphicsDrivers\Scheduler` | após reiniciar |
| 72 | `ThreadDpcEnable` = 0 | apagar o valor em `Session Manager\kernel` | após reiniciar |
| 84 | `ForegroundLockTimeout` = 0 | gravar 200000 em `HKCU\Control Panel\Desktop` | no próximo logon |
| 86 | economia de energia "sempre ligada" na tomada | **pendente**, o app não mexe: a documentação não diz onde o botão das Configurações grava; `ESBATTTHRESHOLD` = 100 não é documentado como "sempre ligada", e a política `EnableEnergySaver` é de administrador | a conferir |

Atualizado em 16/12/2026 ([decisão 22](direcao.md#versão-0150)): na linha 44, os
relatórios indicavam trocar só a partir de Alto desempenho ou Desempenho máximo,
sem mexer em planos de fabricante nem no plano do Atlas. Vale a decisão 22.

No TDR, a decisão 20 cita o TDR desligado; os níveis e prazos abaixo do padrão
vêm do relatório do grupo C. Ele também sugeria apagar `TdrDebugMode`,
`TdrTestMode`, `TdrLimitCount`, `TdrLimitTime` e o
`GlobalTimerResolutionRequests`, e o do grupo D, devolver
`ForegroundLockTimeout` para qualquer valor menor que 200000. A decisão não cita
esses casos.

### Achados da revisão

- **Linha 44.** A parte "Allow Throttle States" não recebeu veredito próprio.
- **Linha 64 (modo Melhor desempenho): não entra.** Não há ganho medido em jogo.
  O relatório do grupo C a punha com o vigia por uma medição sintética em
  notebook ([PCWorld](https://www.pcworld.com/article/3196216/three-windows-settings-that-can-make-or-break-your-pc.html),
  PCMark 10, +5,3%), mas a fonte que ele usa para o custo de bateria,
  [MakeUseOf, 04/11/2026](https://www.makeuseof.com/windows-11-power-modes-battery-life-test/),
  mostra desempenho igual na bateria (7-Zip, i7-7600U, uma rodada por modo:
  11,580 GIPS no Equilibrado e 11,574 no Melhor desempenho).
- **Linha 35 (mitigações de CPU).** O [PC-Tuning](https://github.com/valleyofdoom/PC-Tuning#spectre-meltdown-and-cpu-microcode)
  diz que a mitigação de Meltdown é exigida pelo FACEIT. É indício a confirmar,
  não exigência registrada ([anticheat](README.md#anticheat)).

### Páginas que não abriram

Nada delas entrou como número.

- **A:** NVIDIA KB 5157 (403); TechPowerUp sobre o 7950X3D e o 9950X3D2 (403);
  Xbox Support sobre o Modo de Jogo (só carrega por script); artigo de suporte
  4027144 sobre gravação (redireciona); corpo da análise do 7950X3D no Tom's
  Hardware (só a navegação); notas dos drivers 621.14 e 621.24 (404).
- **B:** estudo de MMORPG no `core.ac.uk` (403); estudos de TCP em
  `homepage.iis.sinica.edu.tw` (500); wiki de desenvolvedores da Valve (403 ou
  bloqueio a robôs); `khorvie.tech` (DNS); `technology.riotgames.com/node/125`
  (504; usada a versão em `riotgames.com`); bug e commit do Chromium (vazios);
  Neowin (403).
- **C:** TechSpot e PC Games Hardware (403); AnandTech sobre HPET (redireciona
  para o fórum); blog da AMD sobre modos de energia (sem resposta). As páginas
  da AnandTech e da Adobe foram lidas só no resumo da busca.
- **D:** suporte do FACEIT, ajuda da Epic, WB Games, MathWorks e PCGamingWiki
  (403); HAL/Inria (bloqueio a robôs); artigo da Microsoft sobre desempenho em
  jogos (redireciona).

Vídeos não foram assistidos.

## Registro

| # | Ajuste | Raiz\Chave → valor (item) | Tipo | Escopo | Valores (fonte) | Desfecho | Referência |
|---|---|---|---|---|---|---|---|
| 1 | Modo de Jogo desligado | HKCU\Software\Microsoft\GameBar → `AutoGameModeEnabled` | DWORD | global | 0; 1 = padrão ([M15]) | **barrada por piora medida** na [pesquisa de 15/12](#retriagem-pela-régua-de-pesquisa-15122026); no ciclo, não alcançado (W3): o Windows não dá recursos de jogo ao simulador; fase D `game-mode-off`, `checagem-20261204-141400` | [M15], [R1] |
| 2 | Game DVR | HKCU\System\GameConfigStore → `GameDVR_Enabled` | DWORD | global | 0 ([A5]) | não alcançado (W3): a captura só se prende a jogo reconhecido | [A5] |
| 3 | Captura de apps | HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR → `AppCaptureEnabled` | DWORD | global | 0 ([A5]) | não alcançado (W3) | [A5] |
| 4 | Gravação em segundo plano | HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR → `HistoricalCaptureEnabled` | DWORD | global | 0/1, sem fonte | descartado: W0 (também W3) | — |
| 5 | Política do Game DVR | HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR → `AllowGameDVR` | DWORD | global | 0 = desliga ([M5]) | não alcançado (W3) | [M5], [A5] |
| 6 | Presence writer do Game Bar | HKLM\SOFTWARE\Microsoft\WindowsRuntime\ActivatableClassId\Windows.Gaming.GameBar.PresenceServer.Internal.PresenceWriter → `ActivationType` | DWORD | global | 0 ([A5]) | não alcançado (W3); chave do TrustedInstaller | [A5] |
| 7 | Dicas e atalho de controle do Game Bar | HKCU\Software\Microsoft\GameBar → `ShowStartupPanel`, `GamePanelStartupTipIndex`, `UseNexusForGameBarEnabled` | DWORD | global | 0 / 3 / 0 ([A5]) | não alcançado (W3) | [A5] |
| 8 | Otimizações de tela cheia (FSO) desligadas | HKCU\System\GameConfigStore → `GameDVR_FSEBehaviorMode`, `GameDVR_FSEBehavior`, `GameDVR_HonorUserFSEBehaviorMode`, `GameDVR_DXGIHonorFSEWindowsCompatible` (e `GameDVR_EFSEFeatureFlags`, linha 58) | DWORD (juntos) | global | 2 / 2 / 1 / 1 ([A5]; o mesmo arquivo grava também `GameDVR_DSEBehavior = 2`) | não alcançado (W3): FSO só converte tela cheia exclusiva DXGI, e nenhum simulador a pede ([R2]) | [M8], [A5] |
| 9 | FSO desligadas por exe | HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers → `<caminho do exe>` | REG_SZ de tokens, nome = caminho | por exe | `~ DISABLEDXMAXIMIZEDWINDOWEDMODE` ([M8]; nome não conferido na fonte) | descartado: W4 (também W3) | [M8] |
| 10 | FSO desligadas por variável de ambiente | HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment → `__COMPAT_LAYER` | REG_SZ de tokens | global (todo processo) | `~ DISABLEDXMAXIMIZEDWINDOWEDMODE` ([A5]) | descartado: W4 (também W3) | [A5] |
| 11 | Otimizações para jogos em janela (OWG) | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`SwapEffectUpgradeEnable`) | item de REG_SZ | global | 0/1 ([M6]; nome não conferido na fonte) | não alcançado (W3): só DX10/11 com blt; fase D `owg-on`, execução `20261203-211038` | [M6], [R1] |
| 12 | OWG por app | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `<caminho do exe>` (`SwapEffectUpgradeEnable`) | item de REG_SZ, nome = caminho | por exe | 0/1 ([M6]; nome não conferido na fonte) | descartado: W4 (também W3) | [M6] |
| 13 | VRR do Windows para DX11 | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`VRROptimizeEnable`) | item de REG_SZ | global | 0/1 ([M7]; nome não conferido na fonte) | descartado: W6 (VRR contra a regra `sync-desligado`; também W3) | [M7] |
| 14 | Auto HDR | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`AutoHDREnable`) | item de REG_SZ | global | 0/1 ([M6]; nome não conferido na fonte) | não alcançado (W3): exige tela HDR e jogo reconhecido; muda a cor | [M6] |
| 15 | Preferência de GPU por app | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `<caminho do exe>` (`GpuPreference`) | item de REG_SZ, nome = caminho | por exe | 0 padrão / 1 economia / 2 alto desempenho ([M6]; nome não conferido na fonte) | descartado: W7 (só há escolha com mais de uma GPU; também W4) | [M6] |
| 16 | HAGS | HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers → `HwSchMode` | DWORD | global | 1 desligado / 2 ligado ([M9]) | já medido com reinício (W1 reaberto): `hags-1`, não promovido (DX11 piora, DX12 sem efeito, Vulkan melhora sem confirmação; [`candidatos-sistema.md`](candidatos-sistema.md#resultado-do-hags-1-12122026)); `hags-2` não se aplica a um PC com HAGS já ligado; o ligado é a regra `hags-ligado`, por decisão do dono, com essa rodada só e sem confirmação | [M9] |
| 17 | MPO desligado | HKLM\SOFTWARE\Microsoft\Windows\Dwm → `OverlayTestMode` | DWORD | global | 5 ([N1]) | descartado: W1 (o Bevy DX12 em plano de overlay seria alcançado) | [N1] |
| 18 | MPO desligado (forma nova) | HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers → `DisableOverlays` | DWORD | global | 1, sem fonte | descartado: W0 (também W1) | — |
| 19 | Power throttling desligado (global) | HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling → `PowerThrottlingOff` | DWORD | global | 1 ([M4]) | não alcançado (W3): o processo em primeiro plano com foco já roda em QoS alto ([M3]); também W5 | [M3], [M4] |
| 20 | Power throttling por processo | API `SetProcessInformation(ProcessPowerThrottling)`, `powercfg /powerthrottling` | não é registro | por exe | ([M3]) | descartado: W4 (também W5) | [M3] |
| 21 | Prioridade de CPU alta | HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 3 ([M14]) | já medido (W8): `prioridade-alta-jogo`, fora sem ganho; execuções `20261204-141558` e `20261204-143312`, `decidir 20261204-143913` | [M14], [R1] |
| 22 | Prioridade de CPU acima do normal | IFEO\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 6 ([M14]; `acima_do_normal` no catálogo) | já medido (W8): `prioridade-acima-normal-jogo`, fora sem ganho; mesmas execuções e `decidir` da linha 21 | [M14], [R1] |
| 23 | Prioridade de CPU tempo real | IFEO\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 4 ([C1]: a versão lida em 15/12 lista 4 como tempo real, sem a ressalva de que o IFEO não o honra, anotada em 04/12) | descartado: W0 | [C1] |
| 24 | Prioridade de E/S | IFEO\{exe}\PerfOptions → `IoPriority` | DWORD | por exe | 0 muito baixa / 1 baixa / 2 normal = padrão e teto ([C1], [M16]) | descartado: W0 (nenhum valor citado acima do padrão) | [C1], [M16] |
| 25 | Prioridade de página (memória) | IFEO\{exe}\PerfOptions → `PagePriority` | DWORD | por exe | 1–5, 5 normal = padrão e teto ([C1], [C2]) | descartado: W0 (nenhum valor citado acima do padrão) | [C1], [C2] |
| 26 | MMCSS: reserva para tarefas de fundo | HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile → `SystemResponsiveness` | DWORD | global | padrão 20, em passos de 10; abaixo de 10 volta a 20 ([M1]); o Atlas grava 10 ([A2]) | descartado: W2 (também W3: só threads no MMCSS) | [M1], [A2] |
| 27 | MMCSS: tarefa Games | HKLM\…\Multimedia\SystemProfile\Tasks\Games → `Priority`, `Scheduling Category`, `Affinity`, `Background Only` (`GPU Priority`, `SFIO Priority` e `Clock Rate` sem efeito) | DWORD e REG_SZ simples | global | campos e faixas em [M1]; `GPU Priority` e `SFIO Priority` não são usados, a garantia de `Clock Rate` saiu no Windows 7 ([M1]) | não alcançado (W3): nenhum simulador registra thread no MMCSS ([R2]) | [M1] |
| 28 | Network throttling | HKLM\…\Multimedia\SystemProfile → `NetworkThrottlingIndex` | DWORD | global | origem e efeito em [P10] | descartado: W1 (lido na partida; também W3: sem rede) | [P10] |
| 29 | Separação de prioridade, valor padrão | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x26 (38) = padrão do cliente, equivalente a 0x2 ([M2], [P1], [P2]); o Atlas grava o mesmo ([A3]) | descartado: W2 (outros valores: linhas 55 e 56) | [M2], [P1], [A3] |
| 30 | Resolução global do timer | HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\kernel → `GlobalTimerResolutionRequests` | DWORD | global | 1 ([A6]); comportamento em [M10] | descartado: W1 (também W3: os simuladores não pedem resolução de timer, [R2]; e W5) | [M10], [A6] |
| 31 | Aceleração do mouse desligada | HKCU\Control Panel\Mouse → `MouseSpeed`, `MouseThreshold1`, `MouseThreshold2` | REG_SZ simples | global | "0" ([M13], [A4]) | descartado: W2 (também W1: gravado só no registro, vale após logoff; muda a UX) | [M13], [A4] |
| 32 | VBS | HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard → `EnableVirtualizationBasedSecurity` | DWORD | global | 0/1 ([M11]) | **fora de vez** (15/12/2026): o app nunca desliga a VBS, exigida pelo Riot Vanguard e pelo FACEIT ([regra de anticheat](README.md#princípios)); antes, reaberto (W1) para `vbs-0` (o Atlas a desliga na instalação por padrão, [A12], mas no PC de medição ela está ligada) | [M11], [M18], [A7], [A12] |
| 33 | Integridade de memória (HVCI) | HKLM\…\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity → `Enabled` | DWORD | global | 0/1 ([M11]) | **fora de vez** (15/12/2026): o app nunca desliga a HVCI, exigida pelo Riot Vanguard ([regra de anticheat](README.md#princípios)); antes, reaberto (W1) para `hvci-0` | [M11], [M18], [A7], [A12] |
| 34 | Isolamento de núcleo: pilha imposta por hardware no kernel, proteção LSA | HKLM\…\DeviceGuard\Scenarios\KernelShadowStacks → `Enabled`; HKLM\SYSTEM\CurrentControlSet\Control\Lsa → `RunAsPPL` | DWORD | global | sem valor conferido | descartado: W0 (também W1; reduz segurança) | — |
| 35 | Mitigações de CPU (Spectre/Meltdown) | HKLM\…\Session Manager\Memory Management → `FeatureSettingsOverride`, `FeatureSettingsOverrideMask` | DWORD | global | 3 / 3 ([M17]) | **não passa** na [pesquisa de 15/12](#retriagem-pela-régua-de-pesquisa-15122026): nenhuma medição em jogo no Windows 11 com CPU recente (reduz segurança; os AMD não são vulneráveis ao Meltdown, e nas CPUs afetadas o 3/3 também desliga MDS, TAA, L1TF e SSBD, [M17]); antes, reaberto (W1) para `mitigacoes-cpu-0` | [M17], [A10] |
| 36 | Notificações (toasts) | HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications → `ToastEnabled` | DWORD | global | 0/1 | não alcançado (W3): nenhuma notificação durante a execução; muda a UX | — |
| 37 | Não perturbe / assistente de foco | Cloud Data Store `Windows.Data.DoNotDisturb.QuietHoursSettings` | binário | global | ([M12]) | descartado: W4 | [M12] |
| 38 | Transparência | HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize → `EnableTransparency` | DWORD | global | 0/1 ([M12]) | não alcançado (W3): o quadro dos simuladores não passa pela composição do DWM | [M12] |
| 39 | Efeitos visuais e animações | HKCU\…\Explorer\VisualEffects → `VisualFXSetting`; HKCU\Control Panel\Desktop\WindowMetrics → `MinAnimate` | DWORD; REG_SZ | global | 3; "0" ([A8]) | descartado: W2 (também W1: logoff) | [A8] |
| 40 | Apps em segundo plano | HKCU\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications → `GlobalUserDisabled` | DWORD | global | 1 ([A8]) | descartado: W2 | [A8] |
| 41 | Fault Tolerant Heap | HKLM\SOFTWARE\Microsoft\FTH → `Enabled` | DWORD | global | 0 ([A8]) | descartado: W2 | [A8] |
| 42 | Overlays de terceiros (Steam, Discord, NVIDIA App, RTSS) | configuração de cada programa | outro | por programa | — | descartado: W4 (não é ajuste do Windows) | — |
| 43 | Overlay do Game Bar removido | pacote Appx `Microsoft.XboxGamingOverlay` | pacote | global | ([A5]) | descartado: W4 | [A5] |
| 44 | Plano de energia (Desempenho máximo, estacionamento de núcleos, "Allow Throttle States") | `powercfg` | plano de energia | global | o Atlas aplica plano próprio com "Allow Throttle States" desligado ([A9], [A13]) | **barrada por piora medida** (estacionamento de núcleos desligado) na [pesquisa de 15/12](#retriagem-pela-régua-de-pesquisa-15122026); no ciclo, descartado: W4 (também W5; e W2 no plano do Atlas, opção marcada por padrão, [A12]) | [A9], [A12], [A13] |
| 45 | CPU idle desligado | `powercfg` | plano de energia | global | ([A11], opcional) | descartado: W4 (também W5) | [A11] |
| 46 | HPET / dynamic tick | `bcdedit` `useplatformclock`, `disabledynamictick` | BCD | global | — | descartado: W4 (também W1) | — |
| 47 | Fila de dados do mouse e do teclado | HKLM\SYSTEM\CurrentControlSet\Services\mouclass\Parameters → `MouseDataQueueSize` (e `kbdclass`) | DWORD | global | padrão 100 ([P11]) | descartado: W1 (o driver lê na partida; também W3: entrada sintética) | [P11] |
| 48 | Páginas grandes | IFEO\{exe} → `UseLargePages` | DWORD + direito "Bloquear páginas na memória" | por exe | sem valor conferido | descartado: W4 (exige política de direitos; chave fora de `PerfOptions`) | — |
| 49 | Mitigações por exe (CFG etc.) | IFEO\{exe} → `MitigationOptions` | REG_BINARY | por exe | — (o Riot Vanguard exige o Control Flow Guard, CFG, ligado [[S33]](https://support.riotgames.com/en-us/riot/client/error-van-9002)) | descartado: W4 (também W7) | — |
| 50 | Exclusão do Defender para o jogo | `Add-MpPreference -ExclusionPath` | outro | por pasta | — | descartado: W4 (reduz segurança) | — |
| 51 | Interrupções MSI / afinidade | HKLM\SYSTEM\CurrentControlSet\Enum\PCI\…\Interrupt Management | DWORD por dispositivo | por dispositivo | — | descartado: W1 (também W7) | — |
| 52 | SysMain, indexação, Windows Search | serviços | serviço | global | — | descartado: W4 | [A1] |
| 53 | Cache do sistema / kernel paginável | HKLM\…\Session Manager\Memory Management → `LargeSystemCache`, `DisablePagingExecutive` | DWORD | global | 0/1 ([M2] expõe `LargeSystemCache`) | descartado: W1 | [M2] |
| 54 | Divisão do svchost | HKLM\SYSTEM\CurrentControlSet\Control → `SvcHostSplitThresholdInKB` | DWORD | global | ([A8]; o script do Atlas grava `SvcHostSplitDisable` em cada serviço, não este valor [[S39]](https://raw.githubusercontent.com/Atlas-OS/Atlas/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Scripts/Tweaks/performance/system/disable-service-host-split.ps1)) | descartado: W2 (também W1) | [A8] |
| 55 | Separação de prioridade: quantum longo e variável, primeiro plano 3:1 | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x16 (22): 36/6 na tabela de [P1]; "smoothest" em [P13]; vale sem reinício ([P1], [P3]) | **não passa** na [pesquisa de 15/12](#retriagem-pela-régua-de-pesquisa-15122026) (uma medição, sem efeito); o lote W1 (`win32ps-16`) não é mais exigido | [P1], [P2], [P3], [P13] |
| 56 | Separação de prioridade: quantum curto e fixo, sem impulso | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x28 (40): 18/18 em [P1] (0x29 e 0x2A equivalem); "snappiest" em [P13]; vale sem reinício ([P1], [P3]) | **não passa** na [pesquisa de 15/12](#retriagem-pela-régua-de-pesquisa-15122026) (uma medição, sem efeito); o lote W1 (`win32ps-28`) não é mais exigido | [P1], [P2], [P3], [P13] |
| 57 | FPS mínimo do DWM para overlay | HKLM\SOFTWARE\Microsoft\Windows\Dwm → `OverlayMinFPS` | DWORD | global | 0 ([P4]: zero torna **mais** provável o uso de plano de overlay; não desliga o MPO, como guias dizem) | não alcançado (W3): só importa a swap chain de FPS baixo; o Bevy DX12 já está em plano de overlay e o `nvt-sim` em flip independente | [P4] |
| 58 | Bits do FSE aprimorado | HKCU\System\GameConfigStore → `GameDVR_EFSEFeatureFlags` | DWORD | global | bits sem documentação ([P5]) | descartado: W0 (também W3) | [P5], [A5] |
| 59 | "Lembrar que é um jogo" | HKCU\System\GameConfigStore\Children\{GUID} → `MatchedExeFullPath`, `Flags`… | chave por GUID, exe num valor | por exe | escrito pelo Game Bar | descartado: W4 | — |
| 60 | Perfil do Modo de Jogo | HKCU\System\GameConfigStore → `Win32_AutoGameModeDefaultProfile`, `Win32_GameModeRelatedProcesses` | REG_BINARY | global | sem fonte | descartado: W0 (também W4) | — |
| 61 | GPU de alto desempenho padrão | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`HighPerfAdapter`) | item de REG_SZ | global | só fórum; exige duas GPUs dedicadas | descartado: W0 (também W7) | — |
| 62 | Prioridade de GPU por processo | API `D3DKMTSetProcessSchedulingPriorityClass` | não é registro | por processo | ([P6]) | descartado: W4 | [P6] |
| 63 | Prioridade da thread de GPU | API `IDXGIDevice::SetGPUThreadPriority` (no próprio app) | não é registro | por dispositivo | — | descartado: W4 | — |
| 64 | Modo de energia "Melhor desempenho" | `powercfg /setactiveoverlay`; PowerSchemes → `ActiveOverlayAcPowerScheme` | REG_SZ de GUID + API | global | ([P7]); só existe sobre o plano Equilibrado | descartado: W4 (também W5) | [P7] |
| 65 | Modo Xbox (tela cheia) | app Xbox e Configurações > Jogos | outro | global | ([P9]) | descartado: W4 (muda a interface) | [P9] |
| 66 | Limite de raw input para apps em segundo plano | sem chave documentada | — | global | só imprensa | descartado: W0 (também W3) | — |
| 67 | Suspensão seletiva USB/HID | HKLM\SYSTEM\CurrentControlSet\Enum\USB\…\Device Parameters → `SelectiveSuspendEnabled`; Services\USB → `DisableSelectiveSuspend` | DWORD | por dispositivo / global | ([P8]); HID já vem sem suspensão seletiva | descartado: W1 (também W2: o Atlas desliga a economia de energia dos dispositivos, [A13]; e W3: entrada sintética) | [P8], [A13] |
| 68 | Iluminação dinâmica | HKCU\Software\Microsoft\Lighting → `AmbientLightingEnabled` | DWORD | global | 0 ([A14]) | descartado: W2 | [A14] |
| 69 | Timer por processo | API `SetProcessInformation` (`PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`) | não é registro | por processo | ([M10]) | descartado: W4 (também W3, [R2]) | [M10] |
| 70 | TDR | HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers → `TdrDelay`, `TdrLevel` | DWORD | global | documentação de driver; não é ajuste de desempenho | descartado: W1 | — |
| 71 | Preempção da GPU | HKLM\…\GraphicsDrivers\Scheduler → `EnablePreemption` e afins | DWORD | global | sem fonte para jogo | descartado: W0 (também W1) | — |
| 72 | Timers e DPC do kernel | HKLM\…\Session Manager\kernel → `DistributeTimers`, `ThreadDpcEnable`, `SerializeTimerExpiration` | DWORD | global | sem fonte da Microsoft | descartado: W0 (também W1) | — |
| 73 | Tolerância de latência e estimativa de energia | HKLM\SYSTEM\CurrentControlSet\Control\Power → `LatencyToleranceDefault`…, `ExitLatency`, `EnergyEstimationEnabled`, `CoalescingTimerInterval` | DWORD | global | sem fonte da Microsoft | descartado: W0 (também W1, W5) | — |
| 74 | Chaves do driver NVIDIA no registro | HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000 → `PerfLevelSrc` etc.; Services\nvlddmkm\Parameters → `ThreadPriority` | DWORD | global | sem fonte oficial | descartado: W0 (também W1, W7) | — |
| 75 | MMCSS não documentado | HKLM\…\Multimedia\SystemProfile → `NoLazyMode`, `LazyModeTimeout`, `AlwaysOn`; Tasks\Games → `Latency Sensitive` | DWORD / REG_SZ | global | fora de [M1] | descartado: W0 (também W3) | — |
| 76 | MMCSS das tarefas do DWM | HKLM\…\Multimedia\SystemProfile\Tasks\Window Manager, DisplayPostProcessing | DWORD / REG_SZ | global | campos em [M1], sem valor para jogo | descartado: W0 (também W3) | [M1] |
| 77 | Nagle / ACK atrasado | HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{GUID} → `TcpAckFrequency`, `TCPNoDelay` | DWORD | por interface | sem fonte da Microsoft para jogo | descartado: W0 (também W3: sem rede) | — |
| 78 | Carga de CPU da varredura agendada do Defender | HKLM\SOFTWARE\Policies\Microsoft\Windows Defender\Scan → `AvgCPULoadFactor` | DWORD | global | política do Defender | não alcançado (W3): nenhuma varredura agendada durante a medição; mexe em segurança | — |
| 79 | Compressão de memória | `Disable-MMAgent -MemoryCompression` | outro | global | — | descartado: W4 (também W1) | — |
| 80 | Segment heap por exe | IFEO\{exe} → `FrontEndHeapDebugOptions` | DWORD | por exe | sem fonte da Microsoft para este uso | descartado: W0 | — |
| 81 | Threads do loader por exe | IFEO\{exe} → `MaxLoaderThreads` | DWORD | por exe | só afeta a abertura do processo | descartado: W0 (também W3: fora do quadro) | — |
| 82 | `PerfOptions` em processos do sistema (`dwm.exe`, `audiodg.exe`) | IFEO\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | sem fonte | descartado: W0 (também W3) | — |
| 83 | Atraso e repetição do teclado | HKCU\Control Panel\Keyboard → `KeyboardDelay`, `KeyboardSpeed` | REG_SZ simples | global | ([M13]) | não alcançado (W3): entrada sintética; também W1 (logoff); muda a UX | [M13] |
| 84 | Tempo de trava do primeiro plano | HKCU\Control Panel\Desktop → `ForegroundLockTimeout` | DWORD | global | ([M13]), sem fonte sobre frametime | descartado: W0 (também W1: logoff) | [M13] |
| 85 | Índices do plano de energia pelo registro | HKLM\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes\{plano}\{subgrupo}\{setting} → `ACSettingIndex` | DWORD | global | só vale depois de `PowerSetActiveScheme` | descartado: W4 (também W5) | — |
| 86 | Economia de energia (24H2) | Configurações > Energia | outro | global | desligada na tomada | descartado: W4 (também W5) | — |
| 87 | Taxa de atualização dinâmica (DRR) | configuração de tela | outro | global | só telas com DRR (notebook) | descartado: W7 | — |
| 88 | Exclusões do Defender por política | HKLM\SOFTWARE\Policies\Microsoft\Windows Defender\Exclusions\Paths → `<caminho>` | DWORD, nome = caminho | por pasta | — | descartado: W4 (reduz segurança) | — |
| 89 | Plataforma de Máquina Virtual (Virtual Machine Platform, VMP) | recurso opcional do Windows, em "Turn Windows features on or off" ([C3]) | recurso opcional | global | desligar o recurso, junto com a integridade de memória ([M19], via [C3] e [C5]); religar ao terminar de jogar | descartado: W4 (o recurso não é valor do registro nem item de REG_SZ; também W1: pode pedir reinício, [C3]). Entrou na retriagem de 15/12/2026; a fonte [M19] está retirada (frases só pela imprensa) e não conta como fonte oficial a favor | [M19], [C3], [C5] |

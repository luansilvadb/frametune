# Varredura do Windows (busca aberta, fase E4)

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
  (`GameDVR_Enabled = 0`, `AppCaptureEnabled = 0`) e VBS ligado (escolha feita
  na instalação).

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
| [N1] | NVIDIA KB 5157 (MPO, `OverlayTestMode = 5`, reiniciar) | https://nvidia.custhelp.com/app/answers/detail/a_id/5157/ |
| [C1] | Gist (comunidade) sobre `PerfOptions`: `IoPriority` 0–2, `PagePriority` 1–5, `CpuPriorityClass = 4` não honrado | https://gist.github.com/HelderMagalhaes/899766e74da8cd3923fd47c41c07b320 |
| [C2] | Dump Analysis (2008), `IoPriority`/`PagePriority` em dumps | https://www.dumpanalysis.org/blog/index.php/2008/01/27/io-and-memory-priority-in-vista/ |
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
| pendente (lote W1) — não medido neste ciclo | 2 |
| consultar | 0 |
| não alcançado (W3) | 16 |
| descartado: W0 | 21 |
| reaberto (W1): a medir com reinício | 3 |
| descartado: W1 | 8 |
| descartado: W2 | 8 |
| descartado: W4 | 24 |
| descartado: W6 | 1 |
| descartado: W7 | 2 |
| **Total** | **88** |

Nenhuma linha tem W5 como filtro decisivo; ele aparece como filtro adicional
nas linhas 19, 20, 30, 44, 45, 64, 73, 85 e 86.

## Passadas

- **Reabertura** (12/12/2026, linhas 16, 32, 33 e 35). Descartadas por exigir
  reinício, sem medição; agora o `nvt-medir reinicio` mede entre boots. Fontes
  novas [M17] e [M18]. A linha 16 foi medida no mesmo dia (`hags-1`, campanha
  `20261212-151048`), sem promoção; ligar o HAGS virou a regra `hags-ligado`
  por decisão do dono. As outras três seguem pendentes.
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
  linhas 1 e 11 confirmam `não alcançado` (`game-mode-off`, `owg-on`).

**Lote W1 (pendente: não medido neste ciclo).** `win32ps-16` e `win32ps-28`, HKLM
`SYSTEM\CurrentControlSet\Control\PriorityControl` → `Win32PrioritySeparation`
(DWORD, global, cenário `livre`, com o simulador em primeiro plano; valor atual
0x26). A chave não está em `CHAVES_PERMITIDAS`: uma promoção passaria pelo E5.
Riscos: o `checar` só relê o registro e não prova que o kernel adotou o valor
([P3] usou depuração de kernel); o efeito vale para todo processo em primeiro
plano; a expectativa é baixa (com muitas threads livres a expiração do
quantum quase não troca a thread, e a prioridade de CPU não mudou nada na
fase D); [P1] trata do XP Embedded e não garante versões futuras, e [P3]
confere no Windows 10. Os valores intermediários da tabela de [P1] (0x15,
0x14/0x25, 0x24, 0x18) ficam entre os dois extremos e não entraram no lote;
a passada que fechar o lote W1 os reconsidera.

**Convergência.** A varredura converge quando o lote W1 estiver decidido
(linhas 55 e 56 com desfecho final) e uma passada nova pelas fontes não achar
ajuste alcançável. Em 04/12 ela **não convergiu**: há 2 linhas pendentes. O
ciclo fechou antes do lote W1, a pedido do usuário, com a medição parada no
lote r do driver; nada do lote foi gravado no Windows, e
`Win32PrioritySeparation` segue 0x26. Para completar, num terminal de
administrador na raiz, com o FrameTune instalado desligado e fechado, o PC
sem uso e `estado` = nada aplicado:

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

## Registro

| # | Ajuste | Raiz\Chave → valor (item) | Tipo | Escopo | Valores (fonte) | Desfecho | Referência |
|---|---|---|---|---|---|---|---|
| 1 | Modo de Jogo desligado | HKCU\Software\Microsoft\GameBar → `AutoGameModeEnabled` | DWORD | global | 0; 1 = padrão ([M15]) | não alcançado (W3): o Windows não dá recursos de jogo ao simulador; fase D `game-mode-off`, `checagem-20261204-141400` | [M15], [R1] |
| 2 | Game DVR | HKCU\System\GameConfigStore → `GameDVR_Enabled` | DWORD | global | 0 ([A5]) | não alcançado (W3): a captura só se prende a jogo reconhecido | [A5] |
| 3 | Captura de apps | HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR → `AppCaptureEnabled` | DWORD | global | 0 ([A5]) | não alcançado (W3) | [A5] |
| 4 | Gravação em segundo plano | HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR → `HistoricalCaptureEnabled` | DWORD | global | 0/1, sem fonte | descartado: W0 (também W3) | — |
| 5 | Política do Game DVR | HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR → `AllowGameDVR` | DWORD | global | 0 = desliga ([M5]) | não alcançado (W3) | [M5], [A5] |
| 6 | Presence writer do Game Bar | HKLM\SOFTWARE\Microsoft\WindowsRuntime\ActivatableClassId\Windows.Gaming.GameBar.PresenceServer.Internal.PresenceWriter → `ActivationType` | DWORD | global | 0 ([A5]) | não alcançado (W3); chave do TrustedInstaller | [A5] |
| 7 | Dicas e atalho de controle do Game Bar | HKCU\Software\Microsoft\GameBar → `ShowStartupPanel`, `GamePanelStartupTipIndex`, `UseNexusForGameBarEnabled` | DWORD | global | 0 / 3 / 0 ([A5]) | não alcançado (W3) | [A5] |
| 8 | Otimizações de tela cheia (FSO) desligadas | HKCU\System\GameConfigStore → `GameDVR_FSEBehaviorMode`, `GameDVR_FSEBehavior`, `GameDVR_HonorUserFSEBehaviorMode`, `GameDVR_DXGIHonorFSEWindowsCompatible` (e `GameDVR_EFSEFeatureFlags`, linha 58) | DWORD (juntos) | global | 2 / 2 / 1 / 1 ([A5]) | não alcançado (W3): FSO só converte tela cheia exclusiva DXGI, e nenhum simulador a pede ([R2]) | [M8], [A5] |
| 9 | FSO desligadas por exe | HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers → `<caminho do exe>` | REG_SZ de tokens, nome = caminho | por exe | `~ DISABLEDXMAXIMIZEDWINDOWEDMODE` ([M8]) | descartado: W4 (também W3) | [M8] |
| 10 | FSO desligadas por variável de ambiente | HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment → `__COMPAT_LAYER` | REG_SZ de tokens | global (todo processo) | `~ DISABLEDXMAXIMIZEDWINDOWEDMODE` ([A5]) | descartado: W4 (também W3) | [A5] |
| 11 | Otimizações para jogos em janela (OWG) | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`SwapEffectUpgradeEnable`) | item de REG_SZ | global | 0/1 ([M6]) | não alcançado (W3): só DX10/11 com blt; fase D `owg-on`, execução `20261203-211038` | [M6], [R1] |
| 12 | OWG por app | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `<caminho do exe>` (`SwapEffectUpgradeEnable`) | item de REG_SZ, nome = caminho | por exe | 0/1 ([M6]) | descartado: W4 (também W3) | [M6] |
| 13 | VRR do Windows para DX11 | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`VRROptimizeEnable`) | item de REG_SZ | global | 0/1 ([M7]) | descartado: W6 (VRR contra a regra `sync-desligado`; também W3) | [M7] |
| 14 | Auto HDR | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `DirectXUserGlobalSettings` (`AutoHDREnable`) | item de REG_SZ | global | 0/1 ([M6]) | não alcançado (W3): exige tela HDR e jogo reconhecido; muda a cor | [M6] |
| 15 | Preferência de GPU por app | HKCU\Software\Microsoft\DirectX\UserGpuPreferences → `<caminho do exe>` (`GpuPreference`) | item de REG_SZ, nome = caminho | por exe | 0 padrão / 1 economia / 2 alto desempenho ([M6]) | descartado: W7 (só há escolha com mais de uma GPU; também W4) | [M6] |
| 16 | HAGS | HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers → `HwSchMode` | DWORD | global | 1 desligado / 2 ligado ([M9]) | já medido com reinício (W1 reaberto): `hags-1`, não promovido (DX11 piora, DX12 sem efeito, Vulkan melhora sem confirmação; [`candidatos-sistema.md`](candidatos-sistema.md#resultado-do-hags-1-12122026)); `hags-2` não se aplica a um PC com HAGS já ligado; o ligado é a regra `hags-ligado`, por decisão do dono, com essa rodada só e sem confirmação | [M9] |
| 17 | MPO desligado | HKLM\SOFTWARE\Microsoft\Windows\Dwm → `OverlayTestMode` | DWORD | global | 5 ([N1]) | descartado: W1 (o Bevy DX12 em plano de overlay seria alcançado) | [N1] |
| 18 | MPO desligado (forma nova) | HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers → `DisableOverlays` | DWORD | global | 1, sem fonte | descartado: W0 (também W1) | — |
| 19 | Power throttling desligado (global) | HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling → `PowerThrottlingOff` | DWORD | global | 1 ([M4]) | não alcançado (W3): o processo em primeiro plano com foco já roda em QoS alto ([M3]); também W5 | [M3], [M4] |
| 20 | Power throttling por processo | API `SetProcessInformation(ProcessPowerThrottling)`, `powercfg /powerthrottling` | não é registro | por exe | ([M3]) | descartado: W4 (também W5) | [M3] |
| 21 | Prioridade de CPU alta | HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 3 ([M14]) | já medido (W8): `prioridade-alta-jogo`, fora sem ganho; execuções `20261204-141558` e `20261204-143312`, `decidir 20261204-143913` | [M14], [R1] |
| 22 | Prioridade de CPU acima do normal | IFEO\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 6 ([M14]; `acima_do_normal` no catálogo) | já medido (W8): `prioridade-acima-normal-jogo`, fora sem ganho; mesmas execuções e `decidir` da linha 21 | [M14], [R1] |
| 23 | Prioridade de CPU tempo real | IFEO\{exe}\PerfOptions → `CpuPriorityClass` | DWORD | por exe | 4, não honrado pelo IFEO ([C1]) | descartado: W0 | [C1] |
| 24 | Prioridade de E/S | IFEO\{exe}\PerfOptions → `IoPriority` | DWORD | por exe | 0 muito baixa / 1 baixa / 2 normal = padrão e teto ([C1], [M16]) | descartado: W0 (nenhum valor citado acima do padrão) | [C1], [M16] |
| 25 | Prioridade de página (memória) | IFEO\{exe}\PerfOptions → `PagePriority` | DWORD | por exe | 1–5, 5 normal = padrão e teto ([C1], [C2]) | descartado: W0 (nenhum valor citado acima do padrão) | [C1], [C2] |
| 26 | MMCSS: reserva para tarefas de fundo | HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile → `SystemResponsiveness` | DWORD | global | padrão 20, em passos de 10; abaixo de 10 volta a 20 ([M1]); o Atlas grava 10 ([A2]) | descartado: W2 (também W3: só threads no MMCSS) | [M1], [A2] |
| 27 | MMCSS: tarefa Games | HKLM\…\Multimedia\SystemProfile\Tasks\Games → `Priority`, `Scheduling Category`, `Affinity`, `Background Only` (`GPU Priority`, `SFIO Priority` e `Clock Rate` sem efeito) | DWORD e REG_SZ simples | global | campos e faixas em [M1]; `GPU Priority` e `SFIO Priority` não são usados, a garantia de `Clock Rate` saiu no Windows 7 ([M1]) | não alcançado (W3): nenhum simulador registra thread no MMCSS ([R2]) | [M1] |
| 28 | Network throttling | HKLM\…\Multimedia\SystemProfile → `NetworkThrottlingIndex` | DWORD | global | origem e efeito em [P10] | descartado: W1 (lido na partida; também W3: sem rede) | [P10] |
| 29 | Separação de prioridade, valor padrão | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x26 (38) = padrão do cliente, equivalente a 0x2 ([M2], [P1], [P2]); o Atlas grava o mesmo ([A3]) | descartado: W2 (outros valores: linhas 55 e 56) | [M2], [P1], [A3] |
| 30 | Resolução global do timer | HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\kernel → `GlobalTimerResolutionRequests` | DWORD | global | 1 ([A6]); comportamento em [M10] | descartado: W1 (também W3: os simuladores não pedem resolução de timer, [R2]; e W5) | [M10], [A6] |
| 31 | Aceleração do mouse desligada | HKCU\Control Panel\Mouse → `MouseSpeed`, `MouseThreshold1`, `MouseThreshold2` | REG_SZ simples | global | "0" ([M13], [A4]) | descartado: W2 (também W1: gravado só no registro, vale após logoff; muda a UX) | [M13], [A4] |
| 32 | VBS | HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard → `EnableVirtualizationBasedSecurity` | DWORD | global | 0/1 ([M11]) | reaberto (W1): `vbs-0`, a medir com reinício (o Atlas a desliga na instalação por padrão, [A12], mas no PC de medição ela está ligada; reduz segurança: só sem anticheat que a exija, [M18]) | [M11], [M18], [A7], [A12] |
| 33 | Integridade de memória (HVCI) | HKLM\…\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity → `Enabled` | DWORD | global | 0/1 ([M11]) | reaberto (W1): `hvci-0`, a medir com reinício (como a linha 32) | [M11], [M18], [A7], [A12] |
| 34 | Isolamento de núcleo: pilha imposta por hardware no kernel, proteção LSA | HKLM\…\DeviceGuard\Scenarios\KernelShadowStacks → `Enabled`; HKLM\SYSTEM\CurrentControlSet\Control\Lsa → `RunAsPPL` | DWORD | global | sem valor conferido | descartado: W0 (também W1; reduz segurança) | — |
| 35 | Mitigações de CPU (Spectre/Meltdown) | HKLM\…\Session Manager\Memory Management → `FeatureSettingsOverride`, `FeatureSettingsOverrideMask` | DWORD | global | 3 / 3 ([M17]) | reaberto (W1): `mitigacoes-cpu-0`, a medir com reinício (reduz segurança; os AMD não são vulneráveis ao Meltdown, [M17]) | [M17], [A10] |
| 36 | Notificações (toasts) | HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications → `ToastEnabled` | DWORD | global | 0/1 | não alcançado (W3): nenhuma notificação durante a execução; muda a UX | — |
| 37 | Não perturbe / assistente de foco | Cloud Data Store `Windows.Data.DoNotDisturb.QuietHoursSettings` | binário | global | ([M12]) | descartado: W4 | [M12] |
| 38 | Transparência | HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize → `EnableTransparency` | DWORD | global | 0/1 ([M12]) | não alcançado (W3): o quadro dos simuladores não passa pela composição do DWM | [M12] |
| 39 | Efeitos visuais e animações | HKCU\…\Explorer\VisualEffects → `VisualFXSetting`; HKCU\Control Panel\Desktop\WindowMetrics → `MinAnimate` | DWORD; REG_SZ | global | 3; "0" ([A8]) | descartado: W2 (também W1: logoff) | [A8] |
| 40 | Apps em segundo plano | HKCU\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications → `GlobalUserDisabled` | DWORD | global | 1 ([A8]) | descartado: W2 | [A8] |
| 41 | Fault Tolerant Heap | HKLM\SOFTWARE\Microsoft\FTH → `Enabled` | DWORD | global | 0 ([A8]) | descartado: W2 | [A8] |
| 42 | Overlays de terceiros (Steam, Discord, NVIDIA App, RTSS) | configuração de cada programa | outro | por programa | — | descartado: W4 (não é ajuste do Windows) | — |
| 43 | Overlay do Game Bar removido | pacote Appx `Microsoft.XboxGamingOverlay` | pacote | global | ([A5]) | descartado: W4 | [A5] |
| 44 | Plano de energia (Desempenho máximo, estacionamento de núcleos, "Allow Throttle States") | `powercfg` | plano de energia | global | o Atlas aplica plano próprio com "Allow Throttle States" desligado ([A9], [A13]) | descartado: W4 (também W5; e W2 no plano do Atlas, opção marcada por padrão, [A12]) | [A9], [A12], [A13] |
| 45 | CPU idle desligado | `powercfg` | plano de energia | global | ([A11], opcional) | descartado: W4 (também W5) | [A11] |
| 46 | HPET / dynamic tick | `bcdedit` `useplatformclock`, `disabledynamictick` | BCD | global | — | descartado: W4 (também W1) | — |
| 47 | Fila de dados do mouse e do teclado | HKLM\SYSTEM\CurrentControlSet\Services\mouclass\Parameters → `MouseDataQueueSize` (e `kbdclass`) | DWORD | global | padrão 100 ([P11]) | descartado: W1 (o driver lê na partida; também W3: entrada sintética) | [P11] |
| 48 | Páginas grandes | IFEO\{exe} → `UseLargePages` | DWORD + direito "Bloquear páginas na memória" | por exe | sem valor conferido | descartado: W4 (exige política de direitos; chave fora de `PerfOptions`) | — |
| 49 | Mitigações por exe (CFG etc.) | IFEO\{exe} → `MitigationOptions` | REG_BINARY | por exe | — | descartado: W4 (também W7) | — |
| 50 | Exclusão do Defender para o jogo | `Add-MpPreference -ExclusionPath` | outro | por pasta | — | descartado: W4 (reduz segurança) | — |
| 51 | Interrupções MSI / afinidade | HKLM\SYSTEM\CurrentControlSet\Enum\PCI\…\Interrupt Management | DWORD por dispositivo | por dispositivo | — | descartado: W1 (também W7) | — |
| 52 | SysMain, indexação, Windows Search | serviços | serviço | global | — | descartado: W4 | [A1] |
| 53 | Cache do sistema / kernel paginável | HKLM\…\Session Manager\Memory Management → `LargeSystemCache`, `DisablePagingExecutive` | DWORD | global | 0/1 ([M2] expõe `LargeSystemCache`) | descartado: W1 | [M2] |
| 54 | Divisão do svchost | HKLM\SYSTEM\CurrentControlSet\Control → `SvcHostSplitThresholdInKB` | DWORD | global | ([A8]) | descartado: W2 (também W1) | [A8] |
| 55 | Separação de prioridade: quantum longo e variável, primeiro plano 3:1 | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x16 (22): 36/6 na tabela de [P1]; "smoothest" em [P13]; vale sem reinício ([P1], [P3]) | **pendente (lote W1) — não medido neste ciclo**: `win32ps-16` | [P1], [P2], [P3], [P13] |
| 56 | Separação de prioridade: quantum curto e fixo, sem impulso | HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl → `Win32PrioritySeparation` | DWORD | global | 0x28 (40): 18/18 em [P1] (0x29 e 0x2A equivalem); "snappiest" em [P13]; vale sem reinício ([P1], [P3]) | **pendente (lote W1) — não medido neste ciclo**: `win32ps-28` | [P1], [P2], [P3], [P13] |
| 57 | FPS mínimo do DWM para overlay | HKLM\SOFTWARE\Microsoft\Windows\Dwm → `OverlayMinFPS` | DWORD | global | 0 ([P4]) | não alcançado (W3): só importa a swap chain de FPS baixo; o Bevy DX12 já está em plano de overlay e o `nvt-sim` em flip independente | [P4] |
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

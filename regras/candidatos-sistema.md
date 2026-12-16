# Ajustes do Windows

> **Registro histórico.** O laboratório que gerava este documento foi removido
> em 16/12/2026. A régua vigente está em [`README.md`](README.md#princípios) e
> em [`direcao.md`](direcao.md).

O FrameTune pode gravar ajustes do Windows como grava as settings do
driver: cada um é uma entrada `[[sistema]]` em [`settings.toml`](settings.toml),
numa lista permitida de chaves do registro, e só entra no app como regra
`estavel` pela [régua](README.md#princípios). O original vai para o estado
antes da gravação, e o **Desfazer tudo** volta cada ajuste (e apaga as chaves
que o app criou). HKLM a tarefa do logon grava; HKCU só a janela, na sessão do
usuário.

Ajustes que exigem reiniciar o PC ou o driver (timer resolution global, MPO)
não foram medidos no simulador, fora os da seção [Com reinício](#com-reinício).
Exigir reinício não os barra no app: decide a régua.

Fica de fora:

- o que o AtlasOS já aplica por padrão: MMCSS (`SystemResponsiveness =
  10`), aceleração do mouse desligada, `Win32PrioritySeparation = 0x26` (o
  próprio padrão do Windows; os outros valores não) e, nas opções da
  instalação marcadas por padrão, economia de energia e VBS desligados.
  Game Bar e otimizações de tela cheia são um ajuste opcional do Atlas, e o
  padrão os deixa ligados (AtlasOS `b0b090c5`, 01/12/2026:
  [`package/atlas.json`](https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/atlas.json)
  e
  [`FSOGameBar.psd1`](https://github.com/Atlas-OS/Atlas/blob/b0b090c5ebb2b8c123bada1ebabd5adc829b03d1/package/Executables/AtlasModules/Toggles/General/FSOGameBar.psd1);
  detalhes em [`varredura-windows.md`](varredura-windows.md)).

## Com reinício

Medidos pelo `nvt-medir reinicio`, com o critério de
[`candidatos-drs.md`](candidatos-drs.md#com-reinício). Só o `hags-1` foi
medido ([resultado](#resultado-do-hags-1-12122026)), sem promoção. Dessa
medição, lida ao contrário, saiu a regra `hags-ligado`, por decisão do dono.
A campanha de `hvci-0`, `vbs-0` e `mitigacoes-cpu-0` foi cancelada em
15/12/2026; o laboratório de reinício segue disponível.

| Candidato | Ajuste |
|---|---|
| `vbs-0` | VBS desligada (`EnableVirtualizationBasedSecurity = 0`; HVCI junto) |
| `hvci-0` | integridade de memória desligada (`HypervisorEnforcedCodeIntegrity\Enabled = 0`) |
| `mitigacoes-cpu-0` | mitigações de Spectre v2 e Meltdown desligadas (`FeatureSettingsOverride` e `FeatureSettingsOverrideMask` = 3) |
| `hags-1`, `hags-2` | HAGS desligado ou ligado (`HwSchMode` = 1 ou 2); mede-se o contrário do estado do PC |

**Caminho para entrar (15/12/2026).** Substitui o caminho anterior, do mesmo
dia: ganho medido e confirmado, como opção desligada por padrão. Aquele
registro está na
[retriagem](varredura-windows.md#retriagem-pela-régua-de-15122026), linhas 32,
33 e 35.

| Candidato | Caminho | Por quê |
|---|---|---|
| `hvci-0` | fora de vez | o Riot Vanguard exige a HVCI, e o app segue o anticheat ([princípios](README.md#princípios)) |
| `vbs-0` | fora de vez | o Riot Vanguard e o FACEIT exigem a VBS |
| `mitigacoes-cpu-0` | não passa na régua de pesquisa ([15/12/2026](varredura-windows.md#retriagem-pela-régua-de-pesquisa-15122026), linha 35) | nenhuma medição em jogo no Windows 11 com CPU recente |

Nenhum anticheat da tabela exige as mitigações: se um dia o `mitigacoes-cpu-0`
passar, o app as desliga por padrão, como qualquer ajuste novo.

No laboratório, desligar proteção depende da trava de anticheat dele, e trava
de UEFI impede a troca. Com a VBS desligada, o que usa o hipervisor (Hyper-V,
WSL, Sandbox) precisa ser conferido: o `reinicio plano` lista o que está ligado
no PC.

### Resultado do `hags-1` (12/12/2026)

Campanha `20261212-151048` (`nvt-sim` cena 3 no DX11, `nvt-bevy` cena 2 no
DX12 e no Vulkan): RTX 2060 SUPER, driver 621.40, Windows 26300.10253,
1920×1080 a 240 Hz, commit `f765400`. Foram 8 boots, 4 com o HAGS ligado (o
original deste PC, a base) e 4 desligado, com 3 sessões de 12 s por API em
cada um. Só houve descoberta, sem confirmação. VBS e HVCI ficaram ligados em
todos os boots. No DX12 do Bevy vale a máscara de latência
(`candidatos-drs.md`, "Simulador Bevy").

**Não promovido: o HAGS fica como está.** O kit deu CONSULTAR, porque há
melhora numa API e piora noutra.

| Candidato | DX11 (`nvt-sim`) | DX12 (Bevy) | Vulkan (Bevy) | Decisão |
|---|---|---|---|---|
| `hags-1` | piora (estabilidade) | sem efeito | melhora (estabilidade) sem confirmação | não promovido |

Diferença com o HAGS desligado; em negrito, o que passou do ruído:

| Métrica | DX11 | DX12 | Vulkan |
|---|---|---|---|
| oscilação | +1,86 % | −0,53 % | **−4,77 %** (melhor) |
| frametime p99 | **+1,80 %** (pior) | −0,59 % | −0,46 % |
| 1% low | −0,98 % | +1,52 % | +1,13 % |
| entrada→tela média | **+1,60 %** (pior) | +0,56 % | +0,56 % |
| entrada→tela p99 | +0,16 % | −1,12 % | −0,37 % |
| CPU→tela média | **+3,89 %** (pior) | +0,50 % | +0,63 % |
| CPU→tela p99 | **+1,32 %** (pior) | −0,10 % | +0,18 % |
| FPS médio | **−3,22 %** (pior) | −0,40 % | +0,60 % |
| início (shaders) | +5,94 % | +0,35 % | −0,94 % |

Quanto a própria base variou entre os 4 boots dela:

| Métrica | DX11 | DX12 | Vulkan |
|---|---|---|---|
| oscilação | 9,3 % | 3,6 % | 4,2 % |
| frametime p99 | 0,5 % | 0,7 % | 1,0 % |
| 1% low | 0,3 % | 1,6 % | 1,3 % |
| entrada→tela média | 0,3 % | 0,2 % | 0,4 % |
| entrada→tela p99 | 0,1 % | 1,1 % | 0,4 % |
| CPU→tela média | 0,4 % | 0,9 % | 0,6 % |
| CPU→tela p99 | 0,4 % | 0,3 % | 0,4 % |
| FPS médio | 0,4 % | 0,9 % | 0,7 % |

- **DX11.** Desligar o HAGS piora o frametime p99, a latência e o FPS, bem
  acima do que a base variou.
- **DX12.** Nada fora do ruído. O 1% low (+1,52 %) é só tendência, e a
  campanha com reinício não tem rodada limítrofe.
- **Vulkan.** Só a oscilação melhorou, pouco acima do que a base variou
  (4,2 %), e não houve confirmação. Ela não mudaria a decisão: a piora no
  DX11 já impede a promoção.
- **Limite.** São cenas de teste em um PC só, não jogos. Fora a confirmação
  que falta (abaixo), medir de novo só faz sentido com outra GPU, outro driver
  ou outra versão do Windows.
- **HAGS ligado: regra por decisão do dono, sem confirmação.** Lida ao
  contrário (ligado contra desligado), a descoberta dá melhora no DX11
  (latência: CPU→tela média −3,75 %, com FPS médio +3,32 %), piora no DX12
  de estabilidade (1% low −1,50 %) e de latência (entrada→tela p99 +1,13 %) e
  piora de estabilidade no Vulkan (oscilação +5,01 %). O DX12 só aparece
  neste sentido porque o critério pede 2 % para melhora e 1 % para piora. A
  latência do DX12 fica fora da decisão, pela máscara do Bevy; as duas
  pioras de estabilidade contam. Pelo critério isso seria CONSULTAR, e ainda
  faltariam 4 + 4 boots novos (`reinicio confirmar`). Em 12/12/2026 o dono,
  avisado das duas coisas, aceitou só esta rodada: `hags-ligado`, em
  `base.toml`. Com a regra no repositório, o
  `reinicio confirmar 20261212-151048` recusa, porque as regras mudaram;
  confirmar agora pede uma campanha nova.
- **`hags-2`.** Não se aplica a este PC, que já tem o HAGS ligado.

## Candidatos

| Candidato | Ajuste | Cenário do simulador |
|---|---|---|
| `prioridade-alta-jogo` | IFEO `<exe>\PerfOptions\CpuPriorityClass = 3` (prioridade alta) | `jogo` (`nvt-sim-jogo.exe`, `nvt-bevy-jogo.exe`) |
| `prioridade-acima-normal-jogo` | IFEO `<exe>\PerfOptions\CpuPriorityClass = 6` (acima do normal; valor do Microsoft Q&A, no catálogo como `acima_do_normal`) | `jogo` (`nvt-sim-jogo.exe`, `nvt-bevy-jogo.exe`) |
| `game-mode-off` | HKCU `GameBar\AutoGameModeEnabled = 0` | `livre` (só por pedido) |
| `owg-on` | HKCU `DirectX\UserGpuPreferences`, `SwapEffectUpgradeEnable=1;` | `legado` (só por pedido) |

`nvt-medir checar` confere, antes de medir, se cada ajuste pegou no
simulador: a prioridade do processo (0x80 alta, 0x8000 acima do normal), o
modo de apresentação e se o Windows deu recursos de jogo a ele.

## Resultado

Checagem e execução `20261203-211038` (cena 3), RTX 2060 SUPER, driver
621.40, Windows 11 26H2, 1920×1080, 4 sessões de 12 s por lado.

| Candidato | Resultado | Decisão |
|---|---|---|
| `prioridade-alta-jogo` | O processo ficou em prioridade alta. Nenhuma métrica mudou além do ruído em DX11, DX12 e Vulkan. | fora: sem ganho medido |
| `game-mode-off` | O Windows não trata o simulador como jogo (sem recursos de jogo), e o Modo de Jogo não muda nada nele. | não alcançado: fica só por pedido |
| `owg-on` | As otimizações já vêm ligadas neste Windows e não promovem a swap chain antiga do simulador (continua "Composed: Copy with GPU GDI"). | não alcançado: fica só por pedido |

Nenhum destes ajustes virou regra. Deles, o catálogo mantém só
`prioridade_cpu`, pronto para uma medição futura em jogo de verdade.

## Resultado da fase D (ciclo de 04/12, simulador Bevy e nvt-sim)

Execuções `20261204-141558` (`nvt-bevy`, cena 2, DX12 e Vulkan, 56 sessões,
16 min 55 s) e `20261204-143312` (`nvt-sim`, cena 3, DX11, 20 sessões,
5 min 51 s): RTX 2060 SUPER, driver 621.40, 1920×1080 a 240 Hz, 4 sessões de
12 s por lado, nenhuma recusada. A base são as regras do repositório
aplicadas pelo `nvt-medir`, com o FrameTune instalado desligado; no DX12 do
Bevy vale a máscara de latência (`candidatos-drs.md`, "Simulador Bevy").
Antes, a checagem `checagem-20261204-141400` (Bevy) mostrou a prioridade
0x80 no `prioridade-alta-jogo` e 0x8000 no `prioridade-acima-normal-jogo`
nas duas APIs; no DX11 as sessões dos dois tiveram a mesma prioridade
(`nvt-sim-jogo.exe`). Decisão conjunta: `decidir 20261204-143913` (sem
`--aplicar`: não houve o que aplicar). **Nenhum ajuste do Windows vira
regra.**

| Candidato | DX11 (`nvt-sim`) | DX12 (Bevy) | Vulkan (Bevy) | Decisão |
|---|---|---|---|---|
| `prioridade-alta-jogo` | sem efeito | sem efeito | sem efeito | fora: sem ganho medido |
| `prioridade-acima-normal-jogo` | sem efeito | sem efeito | sem efeito | fora: sem ganho medido |
| `game-mode-off` | — | — | — | não alcançado (sem medir) |
| `owg-on` | — | — | — | não alcançado |

- **`prioridade-alta-jogo`.** Nenhuma métrica com diferença real. As maiores
  variações são ruído: no DX11 oscilação +11,0 % e frametime p99 −1,5 %; no
  Vulkan FPS +1,2 % e CPU→tela média −1,0 %; no DX12 todas abaixo de 1 %.
  Confirma a medição de 03/12 (`20261203-211038`).
- **`prioridade-acima-normal-jogo`.** Nenhuma métrica com diferença real: no
  DX11 oscilação +2,8 % e frametime p99 −1,0 % (ruído); no DX12 e no Vulkan
  tudo abaixo de 1 %, salvo a latência do DX12 (CPU→tela média +1,0 %), que
  fica fora pela máscara.
- **`game-mode-off`.** Na checagem o Windows não deu recursos de jogo ao
  simulador (`recursos_jogo` falso na base e com o candidato, DX12 e
  Vulkan), como em 03/12 no `nvt-sim`: sem jogo reconhecido, o Modo de Jogo
  não tem o que mudar. Fica "não alcançado", sem medição, e só por pedido.
- **`owg-on`.** As otimizações para jogos em janela agem só em DirectX 10/11
  com a swap chain antiga (blt): o Bevy é DX12/Vulkan com flip, e no
  `nvt-sim --legado` elas já vêm ligadas e não promovem a swap chain (continua
  "Composed: Copy with GPU GDI", execução `20261203-211038`). Fica "não
  alcançado", só por pedido.

Tendências (ganho abaixo de 1 %; nunca viram regra, só ficam registradas):

| Candidato | Estrato | Métrica | Δ | p |
|---|---|---|---|---|
| `prioridade-alta-jogo` | `20261204-141558/jogo/vulkan` | entrada→tela p99 | −0,78 % | ≈ 1/10 |
| `prioridade-alta-jogo` | `20261204-141558/jogo/vulkan` | CPU→tela p99 | −0,35 % | ≈ 1/70 |
| `prioridade-acima-normal-jogo` | `20261204-143312/jogo/dx11` | entrada→tela p99 | −0,54 % | ≈ 1/70 |

Uma promoção de `prioridade_cpu` sairia como CONSULTAR enquanto
`regras/jogos.toml` tiver exes de nome genérico (`cod.exe`,
`Discovery.exe`); sem ganho medido, esse gatilho não chegou a valer. O
catálogo segue com `prioridade_cpu` (`normal`, `acima_do_normal`, `alta`),
sem regra que o use.

## Busca aberta do Windows (ciclo de 04/12)

O registro tem 89 ajustes do Windows: 88 vieram de duas passadas pelas fontes
da Microsoft, da NVIDIA, do AtlasOS e da comunidade no ciclo de 04/12, e a
linha 89 (Plataforma de Máquina Virtual) entrou em 15/12/2026, na retriagem. O
registro completo, com as fontes, os filtros W0–W8 e uma linha por ajuste, está
em [`varredura-windows.md`](varredura-windows.md).

| Desfecho | Ajustes |
|---|---|
| já medido (fase D: `prioridade-alta-jogo`, `prioridade-acima-normal-jogo`) | 2 |
| já medido com reinício (`hags-1`) | 1 |
| barrada por piora medida na pesquisa de 15/12 (desligar o Modo de Jogo; plano de energia e estacionamento de núcleos) | 2 |
| não passa na pesquisa de 15/12 (`mitigacoes-cpu-0`, `win32ps-16`, `win32ps-28`) | 3 |
| fora de vez, por anticheat (`vbs-0`, `hvci-0`) | 2 |
| não alcançado (W3) | 15 |
| descartado (W0 21, W1 8, W2 8, W4 24, W6 1, W7 2) | 64 |
| consultar | 0 |

Em 15/12/2026 todas as linhas menos a 16 (HAGS), a 32 (VBS) e a 33 (HVCI)
passaram pela
[régua de pesquisa](varredura-windows.md#retriagem-pela-régua-de-pesquisa-15122026):
nenhuma passa. Nas linhas que já estavam fora pelos filtros, a tabela acima
guarda o desfecho do ciclo.

A segunda passada achou o único ajuste novo alcançável:
`Win32PrioritySeparation` com valores diferentes do padrão 0x26 (0x16 e
0x28), que a primeira tinha descartado como "o AtlasOS já aplica" (o Atlas
grava só o padrão). A varredura converge quando o lote W1 estiver decidido e
uma passada nova não achar ajuste alcançável. O lote W1 foi decidido pela
pesquisa (não passa) e não precisa ser medido. A passada nova falta: a
pesquisa não procurou ajustes novos.

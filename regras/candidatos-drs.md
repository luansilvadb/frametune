# Candidatos DRS e rejulgamento das regras

> **Registro histórico.** O laboratório que gerava este documento foi removido
> em 16/12/2026. A régua vigente está em [`README.md`](README.md#princípios) e
> em [`direcao.md`](direcao.md).

Settings globais do perfil do driver NVIDIA fora do guia do AtlasOS, à espera
de medição, e o rejulgamento das regras atuais pelo critério de estabilidade.
Um candidato só vira regra `estavel` em `base.toml` pela régua de pesquisa ou
por ganho medido e confirmado no laboratório
([princípios](README.md#princípios)); estar numa lista de "dicas" não conta
como evidência. O `decidir --aplicar` só grava o ganho medido; a regra pela
pesquisa é escrita à mão.

## Critério

A ordem de prioridade é a do projeto: **frametime estável primeiro**, depois
latência, depois FPS médio. Perder FPS médio é aceitável se o frametime ficar
mais estável.

| Grupo | Métricas | Melhor |
|---|---|---|
| 1. Estabilidade | oscilação quadro a quadro, frametime p99, 1% low | menor, menor, maior |
| 2. Latência | entrada→tela e CPU→tela, média e p99 (entrada→fóton em jogo) | menor |
| 3. FPS | FPS médio | maior |

- **Oscilação quadro a quadro:** média de |ftᵢ − ftᵢ₋₁| dividida pela média
  dos dois quadros, em %. Mede o quanto o ritmo varia de um quadro para o
  seguinte (engasgo, tremido), sem depender de a cena ter fases mais pesadas.
- **Diferença real:** teste U de Mann–Whitney exato com 4 sessões de cada
  lado, no mínimo. Melhor: p ≤ 1/70 (faixas separadas com 4 contra 4) e
  ganho de 2 % ou mais na mediana. Pior: p ≤ 1/20 e piora de 1 % ou mais.
  Empate conta a favor da base.
- **Entrada→tela:** o simulador marca quando lê a entrada em cada quadro e o
  PresentMon diz quando o quadro chega à tela. Uma entrada que chega a
  qualquer instante espera a próxima leitura e aparece com aquele quadro (ou
  com o próximo exibido); a média pondera cada quadro pelo intervalo que ele
  cobre, o que pune engasgos.
- **Por API:** o primeiro grupo com diferença real decide. Melhor e pior no
  mesmo grupo dá "misto", e uma melhora junto de uma piora de estabilidade ou
  de latência (noutro grupo) também. Perder FPS médio é aceito.
- **Confirmação:** uma melhora só vale se se repetir em 4 sessões novas de
  base e de candidato, no mesmo grupo, com p ≤ 1/20.
- **Juntando as APIs:** melhora em pelo menos uma e nenhuma piora: **promover**.
  Melhora numa e piora (ou misto) noutra: **consultar** (decisão humana).
  Só piora: fora. Nada fora do ruído: sem ganho medido, não entra pelo
  laboratório (e isso não barra a régua de pesquisa).
- **Rejulgamento:** o candidato `sem-<regra>` mede o nv-tuner sem a regra.
  Ganho aqui quer dizer que a regra atrapalha, e a remoção vai para decisão
  humana; piora confirma a regra.

### Fonte oficial e sem piora

**Substituída em 15/12/2026** pela
[régua de pesquisa](README.md#princípios). O caminho da fonte oficial não vale
mais e fica aqui como histórico. O veredito `sem piora`, descrito abaixo,
continua saindo do laboratório.

A régua substituída, também de 15/12/2026, dava dois caminhos. O de sempre era
o ganho medido e confirmado, descrito acima. O outro dispensava a confirmação
e pedia as duas coisas juntas:

- **Fonte oficial a favor** (substituído). Microsoft, NVIDIA ou o fabricante
  do hardware dizendo que o ajuste ajudava em jogo (desempenho, frametime ou
  latência). Documentação que só descrevia o ajuste não contava. Comunidade
  (fóruns, Blur Busters, AtlasOS, NVIDIA Profile Inspector, imprensa) não era
  fonte oficial. Fonte retirada pelo próprio autor não valia.
- **Medição sem piora.** O `decidir` imprime, abaixo da decisão de cada
  candidato, uma linha `sem piora: sim`, `sem piora: não (…)` ou
  `sem piora: indeterminado (…)`, e guarda o veredito no campo `sem_piora`
  do `decisoes-conjuntas.json`. A conta é a mesma regra de piora do critério,
  API por API, sem limiar novo e sem rodada de confirmação: vale o que a
  descoberta mediu (e a confirmação, se houve).
  - **não:** piora ou misto em alguma API (a perda de FPS junto de uma
    melhora continua aceita), ou o simulador caiu ou travou. O texto diz a
    métrica e a API que pioraram.
  - **indeterminado:** nenhuma piora vista, mas faltou medir: sessões (boots,
    na campanha com reinício) a menos que o mínimo, 4 de cada lado, em
    alguma API; estrato cortado em 2 contra 2 ou rodada limítrofe não
    concluída; API em que o candidato vale e que ninguém mediu; ou nenhuma
    API medida. O texto diz o que faltou. Piora vista vale mais que o que
    falta: dá "não".
  - **sim:** nenhuma API piorou e todas foram medidas. Uma melhora ainda sem
    confirmação não atrapalha.

O veredito não muda a decisão nem o que o `decidir --aplicar` grava, que é só
o caminho de sempre. "Não alcançado" pelo simulador não conta como "sem
piora": API que ninguém mediu deixa o veredito `indeterminado`. Na régua
substituída, a regra pela fonte oficial era escrita à mão em `regras/`, com a
fonte e a medição na `evidencia`, e a régua valia também para trás
([retriagem de 15/12/2026](#retriagem-pela-régua-de-15122026)). Os demais
princípios do [`README.md`](README.md#princípios) continuam (energia fora do
jogo vai para decisão humana, nada que o AtlasOS já aplique).

### Com reinício

No laboratório, o ajuste que só vale depois de reiniciar (VBS, HVCI,
mitigações de CPU, HAGS) é medido pelo `nvt-medir reinicio`, com o mesmo
critério. A campanha de `hvci-0`, `vbs-0` e `mitigacoes-cpu-0` foi cancelada
em 15/12/2026; o laboratório de reinício segue disponível.

- **A unidade é o boot.** Cada boot mede um lado só, com 3 sessões por API
  resumidas pela mediana; o "4 de cada lado" do critério são 4 boots, e a
  confirmação são outros 4 contra 4. Sessões do mesmo boot não são provas
  independentes.
- **Os lados se alternam.** A base e cada candidato aparecem uma vez por
  bloco, na ordem sorteada e depois invertida, para que a variação ao longo
  da campanha pese igual nos dois.
- **Boots comparáveis.** A medição começa entre 3 e 15 minutos depois do
  boot, com o mesmo aquecimento. Mudou o Windows, o driver, a GPU, a tela ou
  o commit, a campanha para. O relatório mostra quanto a base variou.
- **O ajuste tem de valer.** Depois de cada boot, o registro e o estado
  efetivo são conferidos; o que não pegou (trava de UEFI, política) não é
  medido.
- **Confirmar o original.** O kit só confirma sozinho o candidato que
  melhora sem piorar nada. Quando a descoberta mostra o contrário, o
  `reinicio confirmar <campanha>` mede mais 4 boots de cada lado e diz, por
  API, se o original continua melhor. Ele recusa se a GPU, o driver, o
  Windows, a tela, o estado do PC, a cena ou as regras mudaram. A melhora tem
  de repetir no mesmo grupo de métricas, e piora é a que os boots novos
  mostram, mesmo que a descoberta não a tenha visto.
- **Sem piora.** O relatório da campanha traz a linha `sem piora: …` de cada
  candidato, pela regra de piora acima, sobre os boots da descoberta e, se
  houve, os da confirmação: a piora vista em qualquer das duas conta. Menos
  de 4 boots de cada lado numa API dá `indeterminado`. Na confirmação, a
  linha é do candidato contra o original (as comparações do bloco leem o
  original contra o candidato). O veredito também vai para o `sem_piora` do
  `campanha.json`, e a decisão não muda.
- **Anticheat.** Para entrar no app, olhar só o anticheat instalado foi
  **substituído em 15/12/2026** pela
  [régua de pesquisa](README.md#princípios) e pela regra de anticheat que veio
  com ela: o app segue todos os anticheats conhecidos, instalados ou não, e
  nunca desliga a VBS nem a HVCI. O que segue é a trava do laboratório, que
  continua assim no código. Ela só bloqueia a proteção que uma fonte oficial
  diz ser exigida por um anticheat instalado. Hoje: o Riot Vanguard exige VBS
  e HVCI, e o FACEIT exige VBS. Desligar a VBS leva a HVCI junto, então o
  `vbs-0` é bloqueado por quem exige VBS ou HVCI, e o `hvci-0`, que mantém a
  VBS, só por quem exige HVCI. Com o FACEIT instalado, o `hvci-0` passa (com
  aviso) e o `vbs-0` não. Nenhuma fonte diz que um anticheat exija as
  mitigações de CPU: o `mitigacoes-cpu-0` só recebe aviso.
  - **Aviso.** Anticheat instalado sem a exigência na tabela (a fonte não
    diz, a entrada não tem fonte ou ele está fora da tabela) não bloqueia.
    O `reinicio plano` mostra o `AVISO` de cada candidato, e o `iniciar` e o
    `confirmar` o repetem antes de qualquer gravação (com `--sozinho`, antes
    da contagem de 30 s do primeiro reinício).
  - **Falha da varredura** (launcher ilegível, pasta grande demais, jogo
    aberto, lista de serviços ilegível) bloqueia todo candidato que desliga
    proteção: o que não foi lido pode ser justamente o jogo que exige.
  - Para uma proteção passar a ser bloqueada por um anticheat, a tabela
    precisa antes da frase da fonte oficial. As fontes estão em
    `crates/nvt-ambiente/src/trava.rs`.
- **Volta.** O original é guardado antes de cada gravação, e o
  `nvt-medir voltar` desfaz em qualquer ponto (o estado volta a valer no
  reinício seguinte).

## Simulador

`nvt-sim` desenha a mesma cena em **Direct3D 11, Direct3D 12 e Vulkan**, com
quatro fases que se repetem em ciclos de 6 s (no `auto`), um quarto do ciclo
cada:

1. pesada e estável (GPU);
2. leve e estável (FPS alto, fila de frames);
3. **presa na CPU**: cerca de 4000 draw calls pequenas por quadro, cada uma
   trocando de shader e de constantes (custo do driver);
4. alternando pesada e leve (clocks e energia).

Cada sessão tem 2 s de aquecimento fora da medição e 12 s medidos. O
PresentMon fica ligado a passada inteira (`--qpc_time`, um CSV por
processo), e cada sessão é recortada pelo QPC que o simulador registra.

O cenário **jogo** roda o simulador como `nvt-sim-jogo.exe`, com um perfil
DRS de teste igual ao que o FrameTune dá a um jogo competitivo, para medir
regras por jogo e ajustes do Windows por executável. O cenário **legado**
(só por pedido) usa a swap chain antiga do DirectX 11 (modelo blt).

O Vulkan usa o `vulkan-1.dll` do driver (sem Vulkan SDK) e apresenta em
`IMMEDIATE`, que o PresentMon mostra como *Hardware: Legacy Flip*. As três
APIs vão direto para a tela, sem o compositor.

```powershell
cargo run --release -p nvt-medir -- auto                          # todos, nas 3 APIs
cargo run --release -p nvt-medir -- auto lod-bias-clamp --apis dx12,vulkan
```

Cada candidato roda só nas APIs em que pode mudar algo (Low Latency só em
DX11, o método de apresentação só em Vulkan).

## Candidatos

IDs e valores do `NvApiDriverSettings.h` do SDK da NVAPI; o kit confere o
nome de cada setting no driver antes de gravar.

| Candidato | Setting | Valor | Hipótese | [Pesquisa de 15/12](varredura-inspector.md#retriagem-pela-régua-de-pesquisa-15122026) |
|---|---|---|---|---|
| `threaded-optimization-on` | Threaded optimization (0x20C1221E) | On (padrão Auto) | Menos custo de driver na thread do jogo em cenas presas na CPU | não passa: nenhuma medição achada |
| `threaded-optimization-off` | Threaded optimization (0x20C1221E) | Off | O contrário: menos troca de contexto e frametime mais regular | não passa: nenhuma medição achada |
| `vulkan-present-dxgi` | Vulkan/OpenGL present method (0x20D690F8) | Prefer layered on DXGI Swapchain (padrão Auto) | Vulkan pelo caminho de apresentação do DXGI (flip independente) com ritmo mais regular | **barrada**: piora no laboratório; nada publicado |
| `lod-bias-clamp` | Texture filtering - Negative LOD bias (0x0019BB68) | Clamp (padrão Allow) | Mips menos detalhados quando o jogo pede LOD negativo: menos custo de amostragem | não passa: nenhuma medição achada |
| `af-otimizacoes-on` | Anisotropic filter e sample optimization (0x0084CD70, 0x00E73211) | On (hoje Off pela `baseline-filtragem-pela-aplicacao`) | Menos amostras anisotrópicas; com a filtragem em alto desempenho, pode não mudar nada | **barrada** (frágil): piora no laboratório; nada publicado |
| `ansel-off` | NVIDIA Predefined Ansel Usage (0x1035DB89) | Desligado | Sem o hook do Ansel no jogo | não passa: nenhuma medição achada |

**Nota de 16/12/2026.** A
[retriagem pela régua nova](varredura-inspector.md#retriagem-pela-régua-nova-16122026)
muda dois pontos da tabela acima. O `lod-bias-clamp` parte de uma premissa que
não vale: o Clamp não é suportado em DirectX, segundo as notas dos drivers
391.24 e 399.07. E o `af-otimizacoes-on` passa de barrada (frágil) a não entra
([detalhe](varredura-inspector.md#correções-de-registros-antigos)).

Fora por enquanto:

- **Resizable BAR por perfil:** a GPU de medição (Turing) não tem rBAR. Pela
  [pesquisa de 15/12/2026](varredura-inspector.md#retriagem-pela-régua-de-pesquisa-15122026),
  forçar o rBAR fora da lista da NVIDIA está **barrado** como regra geral (piora
  publicada em 0,1% low), e nenhum jogo passa sozinho.

  **Nota de 16/12/2026:** forçar segue barrado, e o rBAR forçado por alguém
  passa a ser corrigido no perfil global e nos jogos instalados, voltando ao
  valor de fábrica. No driver 621.40, a NVIDIA liga o rBAR em 58 perfis e o
  desliga de propósito em 16
  ([correções aprovadas](varredura-inspector.md#correções-aprovadas-pelo-dono)).
- **P-State 0:** é um ajuste de registro, fora do escopo desta rodada (só
  DRS). Continua no kit (`nvt-medir auto pstate0`), fora de `auto todos`.

Os candidatos do guia do Atlas que ficaram de fora (`energia-global`,
`shader-cache-ilimitado`, `low-latency-on`) também foram medidos de novo,
pelo critério novo e nas três APIs.

## Rejulgamento das regras atuais

| Candidato | Regra rejulgada | O que volta ao padrão do driver |
|---|---|---|
| `sem-baixa-latencia` | `baseline-baixa-latencia-ultra` | Low Latency (CPL e Enabled) e Maximum pre-rendered frames |
| `sem-filtragem-alto-desempenho` | `filtragem-alto-desempenho` | Texture filtering - Quality |
| `sem-sync` | `sync-desligado` | V-Sync, recurso global de VRR e estado do G-SYNC |

Regras que o simulador não alcança, e por quê:

- `energia-desempenho-maximo-por-jogo`: só vale no perfil dos jogos
  competitivos, e o simulador não é um deles. O `energia-global` serve de
  aproximação.
- `baseline-shader-cache` e `baseline-filtragem-pela-aplicacao`: gravam o
  próprio padrão do driver; sem elas, nada muda. As otimizações anisotrópicas
  que a segunda desliga são medidas em `af-otimizacoes-on`.
- `baseline-indicadores-desligados`: só desliga overlays de depuração.
- `dlss-*`: o simulador não usa DLSS.

## Resultado

Execução `20261202-115812`: RTX 2060 SUPER, 1920×1080, 3 rodadas de 60 s
por API, 108 sessões. Nenhum candidato novo melhorou o frametime em nenhuma
API: **nada foi promovido**.

| Candidato | DX11 | DX12 | Vulkan | Decisão |
|---|---|---|---|---|
| `threaded-optimization-on` | piora (oscilação +6%) | sem efeito | sem efeito | fora |
| `threaded-optimization-off` | sem efeito | sem efeito | sem efeito | fora, sem ganho |
| `vulkan-present-dxgi` | — | — | piora (oscilação +242%, FPS −24%, CPU→tela +44%) | fora |
| `lod-bias-clamp` | piora (ft p99 +0,7%) | sem efeito | sem efeito | fora |
| `af-otimizacoes-on` | piora (oscilação +4%) | sem efeito | piora (1% low −18%, FPS −2%) | fora |
| `ansel-off` | sem efeito | sem efeito | sem efeito | fora, sem ganho |
| `shader-cache-ilimitado` | piora (ft p99 +0,6%) | sem efeito | sem efeito | fora |
| `energia-global` | piora (oscilação +8%) | sem efeito | sem efeito | fora |
| `low-latency-on` | piora (oscilação +8%) | — | — | fora |

Rejulgamento:

| Candidato | DX11 | DX12 | Vulkan | Leitura |
|---|---|---|---|---|
| `sem-filtragem-alto-desempenho` | ft p99 +18% | ft p99 +17%, CPU→tela +10% | ft p99 +18%, FPS −9% | regra confirmada |
| `sem-sync` | sem efeito | sem efeito | 1% low −20% | regra confirmada |
| `sem-baixa-latencia` | oscilação −16%, CPU→tela média +85% e p99 +98% | sem efeito | CPU→tela média +7% e p99 +9% | regra mantida (decisão humana) |

**`sem-baixa-latencia`:** sem o Ultra e a fila de 1 frame, o DX11 oscila menos
de um quadro para o outro (base 15,6–16,1%, sem a regra 9,4–13,6%), mas o
frametime p99 e o 1% low não mudam além do ruído, e a latência do início do
quadro até a tela quase dobra (média 2,1 → 3,6–3,9 ms; p99 13 → 24–26 ms). No
Vulkan só piora a latência. A fila funda alisa o ritmo dos quadros porque
esconde as variações atrás de mais quadros enfileirados, que é justamente o
atraso que a regra corta. **Decisão: a regra fica** (os picos de frametime,
que são o engasgo que se sente, não melhoram sem ela).

Cuidados com estes números:

- **Ordem fixa.** Nesta execução a base rodava sempre primeiro em cada
  rodada. No DX11 quase todo candidato saiu "pior" por 0,6–1,2% de ft p99 ou
  alguns pontos de oscilação, com o início sempre "melhor" (a base pegava o
  aquecimento de cada rodada): é o rastro de deriva ao longo da rodada, não
  efeito das settings. Daqui em diante o `auto` gira a ordem a cada rodada.
  Nenhum desses candidatos teve ganho, então a decisão não muda.
- **Mudança de regime na 3ª rodada.** No DX11, da 8ª sessão da 3ª rodada em
  diante (`ansel-off`, `sem-baixa-latencia`, `sem-filtragem-alto-desempenho`,
  `sem-sync`), a oscilação caiu para cerca de 10% e o FPS subiu, e a 3ª
  rodada inteira do DX12 e do Vulkan seguiu assim. Algo no PC mudou no meio
  da execução; a terceira sessão desses candidatos está fora da curva.

## Resultado da cena 3

Execução `20261203-211038`: RTX 2060 SUPER, driver 621.40, 1920×1080, cena
3 (ciclos de 6 s, 12 s medidos, entrada→tela), 4 sessões por lado. Levou
16 min, contra cerca de 2 h da execução anterior. **Nenhuma regra muda.**

| Rejulgamento | DX11 | DX12 | Vulkan | Leitura |
|---|---|---|---|---|
| `sem-baixa-latencia` | corte | corte | entrada→tela média +51% | regra confirmada |
| `sem-energia-por-jogo` | sem efeito | corte | 1% low −2,5% | regra confirmada |
| `sem-filtragem-alto-desempenho` | corte | corte | corte | regra mantida |
| `sem-sync` | corte | corte | corte | regra mantida |

"Corte" quer dizer que, depois de 2 sessões de cada lado, tirar a regra já
não tinha como melhorar nenhuma métrica: a regra fica. Nos cortes da
filtragem, o frametime p99 sem a regra já estava cerca de 20% pior nas três
APIs, como na medição anterior.

## Simulador Bevy

**Arquitetura.** O `nvt-bevy` (Bevy 0.20.1, wgpu 30.0.2, fora do workspace,
com lock e CI próprios) desenha uma cidade procedural sem assets: 20 000
prédios instanciados com 16 materiais PBR (o `StandardMaterial` com o laço de
amostras de textura do `nvt-sim`), chão com textura anisotrópica 16×, luz
direcional com sombra em 2 cascatas e até 32 luzes pontuais. As fases, a
câmera e as texturas vêm do `nvt-cena`, com a mesma função do tempo do
`nvt-sim`. O DX12 roda em janela sem borda (*Hardware: Independent Flip*) e
o Vulkan em tela cheia exclusiva (*Hardware: Legacy Flip*), os dois em
`Immediate`. O simulador marca a leitura da entrada e o início de cada quadro
em QPC, e o `nvt-medir` casa isso com o PresentMon como no `nvt-sim`. No DX12
os shaders são compilados com o **DXC** do Windows SDK (`dxcompiler.dll`, ou
o caminho em `NVT_DXC`); sem ele o DX12 não roda.

**Ambiente.** A base de toda sessão são as regras do repositório
(`regras/settings.toml` + `regras/base.toml`), aplicadas pelo próprio
`nvt-medir` com o motor do FrameTune e desfeitas no fim com o DRS comparado
ao de antes. O FrameTune instalado fica desligado (Desfazer tudo) e fechado,
conferido antes de cada sessão. O portão (fase A6) passou: `ambiente plano`,
`ambiente ida-e-volta` com o DRS e o registro iguais aos de antes (Bevy e
`nvt-sim`), `calibrar --sim bevy --sessoes 2` legível nas duas APIs
(`calibracao-20261204-123228`, cena 1) e `checar` do `nvt-sim` com
`SyncInterval 0` e `AllowsTearing 1` em 100 % das linhas nas três APIs
(`checagem-20261204-125418`).

**Configuração fixada: cena `nvt-bevy 2`, pipelined rendering desligado,
latência máxima de quadros 2, semente 1.** A cena 1 não servia como carga: o
DX12 ficava em ~85 FPS em todas as fases. O PresentMon mostrou o porquê: a
GPU ocupada 11–12 ms por quadro no DX12 contra 2,4–4,2 ms no Vulkan, com a
mesma cena. Era o compilador: o wgpu usa o FXC quando não acha o
`dxcompiler.dll`, e o código que ele gera para o PBR do Bevy é 2,4–3,8× mais
lento; com o DXC a
GPU cai para 4,9 ms (pesada) e 2,9 ms (leve), como no Vulkan, e o preparo
dos shaders de 8,6 s para 1,3 s. Os jogos DX12 de hoje usam o DXC. As outras
mudanças da cena 2 vieram da mesma análise (GPU e CPU ocupadas por fase):

| Mudança | Cena 1 | Cena 2 | Por quê |
|---|---|---|---|
| Compilador do DX12 | FXC | DXC | o FXC prendia o DX12 na GPU em todas as fases |
| Amostras na fase pesada | 24 | 96 | com o DXC a pesada ficava presa na CPU |
| Draws da fase da CPU | 4096 | 2048 | cada draw custa ~4 µs de GPU no Bevy: com 4096 a fase ficava presa na GPU (18 ms) |
| Trabalho de CPU da fase da CPU | 2 M passos | 10 M passos | a fase passa a esperar a CPU (GPU ociosa 12–14 ms por quadro) |
| Cascatas de sombra | 4 | 2 | o recorte e a fila de cada cascata prendiam a fase leve na CPU (Vulkan 243 → 273 FPS, DX12 142 → 186) |

Na cena 2, em sessões de 12 s: a fase pesada é presa na GPU nas duas APIs
(GPU 7,3 ms no Vulkan e 8,3 ms no DX12, sem esperar a CPU), a da CPU é presa na CPU
(GPU ocupada ~10 ms de 22–24 ms) e a leve é presa na CPU acima do Hz no Vulkan
(272 FPS) e abaixo dele no DX12 (186 FPS). **O DX12 não passa de 240 Hz na
fase leve**: o custo de CPU por quadro do wgpu no DX12 (~5 ms) é maior que
no Vulkan (~3,6 ms), e isso não muda com a carga. A medição continua válida
porque a trava exige `SyncInterval 0` e `AllowsTearing 1`; o FPS médio do
DX12 fica em ~73 % do Vulkan (123 contra 168 no B3).

**B1: as quatro configurações com a trava** (`checar --sim bevy`, sessões de
4 s, base de `livre`; FPS por fase pelos `.quadros`, amostra→present = da
leitura da entrada ao present do quadro). Todas as 64 sessões passaram a
trava: junção ≥ 98,7 %, `SyncInterval 0` e `AllowsTearing 1` em 100 %, DX12
*Independent Flip*, Vulkan *Legacy Flip*, primeiro plano 1,00 e prioridade
0x80 no `prioridade-alta-jogo`.

| Configuração | Execução | API | Pesada | Leve | CPU | Amostra→present p50 / p99 |
|---|---|---|---|---|---|---|
| pipeline desligado, latência 2 (fixada) | `checagem-20261204-125925` | DX12 | 127 | 184 | 38 | 5,4 / 25,6 ms |
| | | Vulkan | 145 | 283 | 43 | 3,4 / 22,8 ms |
| pipeline desligado, latência 1 | `checagem-20261204-130149` | DX12 | 91 | 179 | 38 | 5,5 / 26,2 ms |
| | | Vulkan | 115 | 281 | 42 | 3,4 / 22,9 ms |
| pipeline ligado, latência 2 | `checagem-20261204-130412` | DX12 | 125 | 219 | 60 | 8,9 / 32,0 ms |
| | | Vulkan | 140 | 367 | 59 | 5,1 / 30,2 ms |
| pipeline ligado, latência 1 | `checagem-20261204-130634` | DX12 | 91 | 182 | 52 | 10,8 / 47,3 ms |
| | | Vulkan | 114 | 280 | 59 | 6,7 / 37,1 ms |

A fixada tem a menor latência: o pipeline ligado soma um quadro à
amostra→present (e é o único jeito de o DX12 chegar perto do Hz na fase leve),
e a latência 1 tira ~30 % da fase pesada sem baixar a latência.

**B2: calibração** (`calibracao-20261204-130928`, 8 bases de 12 s por API,
nenhuma recusada). Coeficiente de variação entre sessões:

| Métrica | DX12 | Vulkan |
|---|---|---|
| oscilação | 3,96 % | 2,67 % |
| frametime p99 | 3,23 % | 0,35 % |
| 1% low | 2,66 % | 0,66 % |
| entrada→tela média | 0,90 % | 0,37 % |
| entrada→tela p99 | 2,96 % | 0,41 % |
| CPU→tela média | 1,34 % | 0,69 % |
| CPU→tela p99 | 2,22 % | 0,35 % |
| FPS médio | 1,53 % | 0,90 % |

Contra o ganho mínimo de 1 % da rodada limítrofe (8×8): no Vulkan só a
oscilação varia mais que 1 %; no DX12 só a entrada→tela média varia menos.
Ganhos de 1–2 % no DX12 dificilmente se separam do ruído.

**B3: controle positivo** (execução `20261204-131454`, estratos `livre/dx12`
e `livre/vulkan`, `--controle`: 4×4 sem corte e 4×4 de confirmação, 48
sessões, nenhuma recusada, 14 min 35 s).

| API | `sem-baixa-latencia`: entrada→tela média (descoberta / confirmação) | Controle |
|---|---|---|
| DX12 | +0,56 % / +0,57 % (ruído) | não passou (previsto: o modo de baixa latência só age em DX9/DX11) |
| Vulkan | +14,47 % / +13,62 % (pior, p ≤ 1/20) | **passou** |

No Vulkan, sem a regra a oscilação cai (−6,5 % e −9,4 %) e o 1% low sobe
(+2,0 % e +2,7 %), como no DX11 do `nvt-sim`: a fila mais funda alisa o ritmo
à custa de latência. O informativo `sem-filtragem-alto-desempenho` piora nas
duas APIs (FPS −3,6 a −5,3 %, entrada→tela média +4,0 a +6,5 %): a regra
`filtragem-alto-desempenho` segue confirmada.

**Máscara** (`MASCARA_BEVY` em `crates/nvt-medir/src/sim.rs`, copiada para o
`meta.json` de cada execução): no **DX12 o grupo latência** (entrada→tela,
CPU→tela, entrada→fóton) sai das decisões do Bevy; estabilidade e FPS
continuam valendo. No Vulkan nada é mascarado.

## Rejulgamento das regras ativas (ciclo de 04/12, simulador Bevy e nvt-sim)

Execuções `20261204-133833` (`nvt-bevy`, cena 2, DX12 e Vulkan, 64 sessões,
19 min 09 s) e `20261204-135804` (`nvt-sim`, cena 3, DX11, 24 sessões,
6 min 52 s): RTX 2060 SUPER, driver 621.40, 1920×1080 a 240 Hz, 4 sessões de
12 s por lado, sem corte, nenhuma sessão recusada. A base são as regras do
repositório aplicadas pelo `nvt-medir`, com o FrameTune instalado desligado;
no DX12 do Bevy vale a máscara de latência (seção anterior). As bases do Bevy
não regrediram contra o controle `20261204-131454`. Decisão conjunta:
`decidir 20261204-140507` (sem `--aplicar`) e `decidir 20261204-140634` (a
mesma decisão, com `--aplicar`, que gravou as anotações em `base.toml`).
**Nenhuma regra sai.**

| Regra | Rejulgamento | DX11 (`nvt-sim`) | DX12 (Bevy) | Vulkan (Bevy) | Decisão |
|---|---|---|---|---|---|
| `filtragem-alto-desempenho` | `sem-filtragem-alto-desempenho` | piora (estabilidade) | piora (FPS) | piora (latência) | confirmada; `evidencia` anotada |
| `energia-desempenho-maximo-por-jogo` | `sem-energia-por-jogo` | sem efeito | sem efeito | piora (estabilidade), na rodada limítrofe | confirmada; `evidencia` anotada |
| `sync-desligado` | `sem-sync` | sem efeito | sem efeito | sem efeito | fica; `motivo` anotado: sem evidência de ganho no simulador |
| `baseline-baixa-latencia-ultra` | `sem-baixa-latencia` | misto (estabilidade) | sem efeito (latência mascarada) | misto (estabilidade) | CONSULTAR → mantida por precedente, aguardando revisão do usuário |
| `baseline-shader-cache` | não há | — | — | — | fica por política (higiene) |
| `baseline-filtragem-pela-aplicacao` | não há | — | — | — | fica por política (higiene) |
| `baseline-indicadores-desligados` | não há | — | — | — | fica por política (higiene) |
| `dlss-cnn-sem-fp8` | não há | — | — | — | sem medição: DLSS é não-objetivo |
| `dlss-recomendado-com-fp8` | não há | — | — | — | sem medição: DLSS é não-objetivo |

Efeitos medidos: Δ da mediana sem a regra contra a base; p do teste U exato
unilateral (1/70 é o menor possível com 4 contra 4, faixas separadas).

- **`sem-filtragem-alto-desempenho`.** DX11: frametime p99 +18,0 %, 1% low
  −16,0 %, entrada→tela média +16,2 % e p99 +20,8 %, CPU→tela média +6,2 % e
  p99 +18,9 %, FPS −6,3 %, todos com p = 1/70 (a oscilação caiu 15,8 %, sem
  diferença real: p ≈ 0,17). DX12: FPS −4,1 % (p = 1/70); entrada→tela média
  +5,5 % e CPU→tela média +5,3 % (p = 1/70) ficam fora da decisão pela
  máscara. Vulkan: entrada→tela média +4,1 %, CPU→tela média +4,3 % e FPS
  −3,8 % (p = 1/70). Como em 02/12 e no B3, a regra se confirma nas três APIs.
- **`sem-energia-por-jogo`** (cenário `jogo`). A descoberta 4×4 não teve
  diferença real em nenhuma API. No Vulkan ela deu ganhos de 1–2 % sem a regra
  (entrada→tela p99 −1,25 % e CPU→tela p99 −1,21 %, p = 1/70), o que agendou
  a rodada limítrofe 8×8 com sessões novas (`jogo/vulkan/limitrofe`): nela o
  ganho sumiu (latência +0,2 a +0,3 %, ruído) e a oscilação piorou +2,6 %
  (p ≈ 0,04, abaixo do limiar de piora de 1/20). Frametime p99 (+0,6 %,
  p ≈ 0,025) e CPU→tela p99 (+0,3 %, p ≈ 0,014) foram para o mesmo lado,
  abaixo do 1 % que conta como piora. Resultado: piora (estabilidade), regra
  confirmada.
- **`sem-sync`.** Nenhuma métrica com diferença real em nenhuma API (as
  maiores variações, oscilação −3,9 % no DX11 e −1,3 % no DX12, são ruído). O
  simulador já apresenta sem sincronismo (`SyncInterval 0`, tearing
  permitido) e a tela de medição não tem VRR, então tirar a regra não tinha o
  que mudar aqui. A regra fica pela medição em jogo citada na `evidencia`.

Tendências (ganho abaixo de 1 %; nunca viram regra, só ficam registradas):

| Rejulgamento | Estrato | Métrica | Δ | p |
|---|---|---|---|---|
| `sem-energia-por-jogo` | `20261204-133833/jogo/dx12` | frametime p99 | −0,81 % | ≈ 1/70 |
| `sem-energia-por-jogo` | `20261204-135804/jogo/dx11` | 1% low | +0,42 % | ≈ 1/10 |
| `sem-sync` | `20261204-135804/livre/dx11` | CPU→tela média | −0,55 % | ≈ 1/18 |

Sem medição, pelo §6.2 do plano:

- **Higiene, ficam por política:** `baseline-shader-cache` e
  `baseline-filtragem-pela-aplicacao` gravam o próprio padrão do driver (sem
  elas nada muda; as otimizações anisotrópicas que a segunda desliga foram
  medidas em `af-otimizacoes-on` e ficaram fora), e
  `baseline-indicadores-desligados` só desliga overlays de depuração.
- **DLSS, não-objetivo:** `dlss-cnn-sem-fp8` e `dlss-recomendado-com-fp8`
  dependem de um jogo com DLSS, e DLSS/Reflex no simulador está fora do
  escopo. As duas ficam com a evidência que já têm.

**`sem-baixa-latencia`: CONSULTAR → mantida por precedente, aguardando
revisão do usuário.** Sem o Ultra e a fila de 1 quadro, a oscilação cai e a
latência sobe, na mesma API:

| API | Oscilação | entrada→tela média | CPU→tela média | Resto |
|---|---|---|---|---|
| DX11 (`nvt-sim`) | −32,9 % | +77,8 % | +89,4 % | entrada→tela p99 +70,5 %, CPU→tela p99 +98,0 %; ft p99 +0,4 % e 1% low +0,2 % (ruído) |
| Vulkan (Bevy) | −10,6 % | +14,3 % | +10,0 % | p99 de latência, ft p99 (−0,7 %) e 1% low (+2,1 %) sem diferença real |
| DX12 (Bevy) | +1,5 % (ruído) | mascarada | mascarada | sem efeito |

As diferenças reais acima têm p = 1/70. O `decidir` não aplica CONSULTAR, e a
regra `baseline-baixa-latencia-ultra` **fica sem mudança**: pelo §6.2 uma
regra só sai quando tirá-la melhora sem piorar nada, e aqui a melhora de
estabilidade vem com a latência quase dobrando no DX11; além disso, esta
mesma troca já tem decisão humana documentada no rejulgamento de 02/12
(seção "Resultado"): a fila funda alisa o ritmo porque esconde as variações
atrás de mais quadros enfileirados, que é o atraso que a regra corta, e os
picos de frametime (ft p99, 1% low) não melhoram sem ela, o que se repete
agora nas duas APIs. O caso fica marcado como **aguardando revisão do
usuário**, porque o critério deste arquivo põe estabilidade acima de latência
e a oscilação é métrica de estabilidade: trocar menos oscilação por mais
latência cabe ao usuário.

## Candidatos pendentes (fase D, ciclo de 04/12)

Mesmas execuções da fase D dos ajustes do Windows
([`candidatos-sistema.md`](candidatos-sistema.md), "Resultado da fase D"):
`20261204-141558` (`nvt-bevy`, cena 2, DX12 e Vulkan) e `20261204-143312`
(`nvt-sim`, cena 3, DX11), RTX 2060 SUPER, driver 621.40, 1920×1080 a
240 Hz, nenhuma sessão recusada; decisão conjunta `decidir 20261204-143913`
(sem `--aplicar`: nada a aplicar). **Nada é promovido.**

| Candidato | DX11 (`nvt-sim`) | DX12 (Bevy) | Vulkan (Bevy) | Decisão |
|---|---|---|---|---|
| `platform-boost-jogo` | sem efeito | sem efeito | piora (estabilidade), na rodada limítrofe | fora: piora |
| `vsync_tear_control` | — | — | — | inalcançável |
| `gsync_app_mode` | — | — | — | inalcançável |
| Resizable BAR | — | — | — | inalcançável |

- **`platform-boost-jogo`** (catálogo `platform_boost = on`, 0x10834FFE, no
  perfil do jogo de teste; energia só com o jogo aberto). No DX11 e no DX12
  nenhuma métrica com diferença real (as maiores, oscilação −4,2 % e −1,6 %,
  são ruído). No Vulkan a descoberta 4×4 deu CPU→tela média −1,11 % e FPS
  +1,35 %, com todas as sessões do mesmo lado, o que agendou a rodada
  limítrofe 8×8 com sessões novas (`jogo/vulkan/limitrofe`): nela o ganho
  sumiu (CPU→tela média −0,27 %, FPS +0,69 %, ruído) e a oscilação piorou
  +2,52 % (p ≤ 1/20). O frametime p99 foi para o mesmo lado (+0,64 %), abaixo
  do 1 % que conta como piora. Resultado: piora (estabilidade), fora.
- **`vsync_tear_control`** (Adaptive V-Sync): só age com o V-Sync ligado, e a
  trava do medidor recusa a sessão sem `SyncInterval 0` e tearing permitido.
- **`gsync_app_mode`**: a regra `sync-desligado` desliga o G-SYNC global e a
  tela de medição não tem VRR ativo; não há o que o modo de aplicação mude.
- **Resizable BAR por perfil**: a GPU de medição (Turing) não tem rBAR. (Nota
  de 16/12/2026: julgado pela pesquisa na
  [retriagem pela régua nova](varredura-inspector.md#retriagem-pela-régua-nova-16122026).)

Os cinco inalcançáveis do ciclo: estes três aqui e, do Windows,
`game-mode-off` e `owg-on` (motivo em `candidatos-sistema.md`).

## Varredura do Inspector (ciclo de 04/12)

Toda setting do driver que a NVAPI ou o NVIDIA Profile Inspector conhecem tem
uma linha com o desfecho no registro
[`varredura-inspector.md`](varredura-inspector.md), inclusive as ocultas,
tratadas como as documentadas.

- **Universo:** 744 IDs, a união das listas do SDK da NVAPI e do Inspector
  (181) com as ocultas que o driver conhece; 728 existem no driver 621.40.
- **Filtros:** valor só de fonte citada (nada inventado nem varrido às
  cegas), nada que exija reinício, sem DLSS e Reflex, só o que os simuladores
  alcançam, nada que conflite com as regras ativas ou com a trava de V-Sync,
  energia só por jogo, nada por arquitetura ou modelo de placa, e fora o que
  não tem mecanismo sobre frametime, latência ou FPS ou só corrige um app.
- **Lotes:** 8 lotes, 43 candidatos, cada um no `nvt-bevy` (DX12 e Vulkan)
  e no `nvt-sim` (DX11) nas APIs em que age, com decisão conjunta do
  `decidir`. A rodada limítrofe disparou 4 vezes e não confirmou nenhuma.
- **Resultado: nenhum ganho promovível até o lote 8.** Pioras claras:
  `0x002ECAF2` (otimização trilinear: estabilidade pior no DX12 e no DX11) e
  `0x0005F512 = 0x53855200` (present do DX10/DX11 em chamada síncrona:
  oscilação e latência cerca de 70 % piores no DX11). O External Quiet Mode
  (`0x10115C8D`, no perfil do jogo) prende o jogo perto de 50 FPS; o `decidir`
  deu Consultar e ele não foi promovido.

  **Corrigido em 16/12/2026:** o `0x002ECAF2 = 1` medido **desliga** a
  otimização trilinear. A piora acima é da trilinear desligada, não ligada
  ([detalhe](varredura-inspector.md#correções-de-registros-antigos)).
- **Sem medir:** o lote r2 (valores da retriagem do `Reference.xml`) e o DX11
  do lote 6 (sessões insuficientes) não foram medidos neste ciclo. Desde
  15/12/2026 não são mais pendência; veja
  [Estado da convergência](varredura-inspector.md#estado-da-convergência).

## Retriagem pela régua de 15/12/2026

**Histórico.** A régua desta retriagem, a de dois caminhos, foi **substituída
em 15/12/2026** pela [régua de pesquisa](README.md#princípios). Os desfechos
abaixo são os da régua antiga. Na nova, a piora medida continua barrando, e
"sem efeito" não barra.

A decisão substituída dizia que uma regra também entrava com fonte oficial
(NVIDIA, Microsoft ou fabricante do hardware) a favor do ajuste em jogo, mais
medição no simulador sem piora; documentação que só descreve a setting e fonte
de comunidade não contavam, e "não alcançado" não era "sem piora".
Os candidatos desta página e os dos lotes da varredura foram retriados: 66
candidatos de driver, dos quais 24 com SemEfeito e medida suficiente. **Nenhum
vira candidato**: 22 não têm fonte oficial a favor, e os 2 que têm texto
oficial (Threaded optimization e Negative LOD bias) só têm descrição, ou fonte
do OpenGL no Linux. O detalhe, as fontes e as contagens estão em
[Retriagem pela régua de
15/12/2026](varredura-inspector.md#retriagem-pela-régua-de-15122026).

- **`threaded-optimization-on`, `threaded-optimization-off`, `lod-bias-clamp`
  e `ansel-off`:** sem efeito, sem fonte oficial a favor. Os três primeiros
  foram remedidos em 04/12 (lotes 1 e 5) e valem esses resultados; a medição
  do `ansel-off` é de 02/12 e o `decidir` a recusa (sem as regras no
  `meta.json`).
- **`vulkan-present-dxgi`, `af-otimizacoes-on`, `low-latency-on`,
  `platform-boost-jogo`:** com piora, fora. O `af-otimizacoes-on` tem texto
  oficial de ganho, mas a piora (medida em 02/12) e a regra
  `baseline-filtragem-pela-aplicacao` o mantêm fora.
- **`shader-cache-ilimitado`:** o simulador não alcança o mecanismo, e o texto
  oficial não diz que Ilimitado ajuda.
- **`energia-global`:** barrado pelo princípio de energia fora do jogo.
- **`vsync_tear_control`, `gsync_app_mode` e Resizable BAR:** seguem
  inalcançáveis.
- **Rejulgamentos:** não mudam; a régua é de entrada, e a regra só sai com
  piora medida.
- **Medição antiga:** as execuções de 04/12 não se juntam com medição de hoje,
  porque o sha de `base.toml` e `settings.toml` mudou em 12/12 (regra
  `hags-ligado`); decidir qualquer um no laboratório pede medição nova.

**Nota de 16/12/2026.** A
[retriagem pela régua nova](varredura-inspector.md#retriagem-pela-régua-nova-16122026)
revê dois pontos desta seção: o Clamp do `lod-bias-clamp` não é suportado em
DirectX ([detalhe](varredura-inspector.md#correções-de-registros-antigos)), e o
rBAR forçado passa a ser corrigido
([detalhe](varredura-inspector.md#correções-aprovadas-pelo-dono)).

## Regras atuais: piora publicada (15/12/2026)

Levantamento do que há publicado de piora em cada regra de
[`base.toml`](base.toml). **É só levantamento: nenhuma regra mudou, e o dono
decide.** O que o laboratório mediu está no
[rejulgamento das regras ativas](#rejulgamento-das-regras-ativas-ciclo-de-0412-simulador-bevy-e-nvt-sim).
O relatório completo fica em `local/pesquisa/driver-d4.md` (fora do git).

- **Sim:** há medição publicada, no nível da régua, mostrando piora.
- **Só relatos:** não há medição desse nível.
- **Não achada:** nada nesta busca, o que não quer dizer que não exista.

| Regra | Piora publicada | Resumo |
|---|---|---|
| `baseline-baixa-latencia-ultra` | só relatos | Há relatos de queda de uso da GPU ([Steam, Indiana Jones, 08/12/2024](https://steamcommunity.com/app/2677660/discussions/0/604141990686262037)) e de stutter, sem medição de piora; a única medição atual achada favorece o Ultra, de 18,7 para 10,8 ms ([TechonRamen, 10/12/2026](https://techonramen.com/best-nvidia-app-settings/)). |
| `energia-desempenho-maximo-por-jogo` | não achada | A única medição atual achada não viu efeito no Cyberpunk ([TechonRamen, 10/12/2026](https://techonramen.com/best-nvidia-app-settings/)). |
| `baseline-shader-cache` | só relatos | Um relato de 2021 de stutter com o cache ligado ([Steam, Destiny 2](https://steamcommunity.com/app/1085660/discussions/0/3079890849104692909)). |
| `baseline-indicadores-desligados` | não achada | Não achei medição, relato nem fonte oficial (busca curta, sem link). |
| `baseline-filtragem-pela-aplicacao` | não achada | O contrário, forçar alta qualidade com AF 16x, custou cerca de 2,5% de FPS ([TechonRamen, 10/12/2026](https://techonramen.com/best-nvidia-app-settings/), com duas mudanças juntas). |
| `filtragem-alto-desempenho` | não achada | A única medição atual achada não viu efeito: 88,7 e 88,1 FPS contra base de 88,6 a 90,3 ([TechonRamen, 10/12/2026](https://techonramen.com/best-nvidia-app-settings/)). |
| `sync-desligado` | não achada | Só o tearing e um argumento antigo de consistência do G-SYNC ([Blur Busters, 2017](https://blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/9/)). |
| `hags-ligado` | piora publicada fora do corte (só relatos pelo corte estrito) | 1% low muito pior em 2 jogos, como Quake 2 RTX (94,4 → 48,3 FPS), mas numa RTX 3080, de 2020, antes do corte de hardware de 2021 ([BabelTechReviews, 03/05/2022](https://babeltechreviews.com/hardware-accelerated-gpu-scheduling-performance/)). |
| `dlss-cnn-sem-fp8` | não achada | Nada contra o preset E; em RTX 20 e 30, o CNN é mais rápido que o transformer ([PurePC, 09/02/2026](https://www.purepc.pl/test-wydajnosc-nvidia-dlss-upscaling-wszystkie-generacje-geforce-rtx)). |
| `dlss-recomendado-com-fp8` | **sim** (FPS) | Em RTX 40 e 50, o transformer mais novo custa alguns por cento de FPS ([PurePC, 09/02/2026](https://www.purepc.pl/test-wydajnosc-nvidia-dlss-upscaling-wszystkie-generacje-geforce-rtx)). |

Pontos para o dono:

- **`dlss-recomendado-com-fp8` custa FPS em RTX 40 e 50, em troca de imagem
  melhor.** No modo Quality, quando a regra troca o CNN pelo preset K, cerca
  de −6% na RTX 4070
  ([PurePC](https://www.purepc.pl/test-wydajnosc-nvidia-dlss-upscaling-wszystkie-generacje-geforce-rtx),
  conta feita sobre os números da página). No modo Performance, de K para M,
  −4% a −5% em RTX 4080 SUPER e 5070 Ti
  ([ComputerBase, 09/01/2026](https://www.computerbase.de/artikel/grafikkarten/nvidia-dlss-4-5-super-resolution-test.95687/seite-3)).
  Jogo que já usa o mesmo modelo não muda. A TechonRamen mediu o override
  "Recommended" sem efeito numa RTX 4070 Laptop (88,8 e 88,2 FPS, contra base
  de 88,6 a 90,3).
- **`dlss-cnn-sem-fp8` usa o preset E** (`dlss_preset` = `e`, ou seja,
  `0x10E41DF3` = 5). A NVIDIA marca o E como obsoleto e já removeu os presets
  A a D ([guia do DLSS
  310.6.0](https://github.com/NVIDIA/DLSS/blob/main/doc/DLSS_Programming_Guide_Release.pdf)).
  Preset obsoleto não é piora medida, e ninguém verificou o que o driver faz se
  o E sair.
- **Energia por jogo pode não ser aplicada.** As notas do driver
  [617.42](https://us.download.nvidia.com/Windows/617.42/617.42-win11-win10-release-notes.pdf)
  listaram que "Prefer Maximum Performance" pode não ser aplicado (bug
  6007998). O item não aparece na 621.01. As notas da 621.40 não abriram.
- **TechonRamen (10/12/2026)** é um blog, num notebook e num jogo, e o autor
  escreve que o interruptor global do Smooth Motion "was on for my testing".

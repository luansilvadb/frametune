# Candidatos DRS e rejulgamento das regras

Settings globais do perfil do driver NVIDIA fora do guia do AtlasOS, à espera
de medição, e o rejulgamento das regras atuais pelo critério de estabilidade.
Como em [`candidatos-atlas.md`](candidatos-atlas.md), um candidato só vira
regra `estavel` em `base.toml` com ganho medido; estar numa lista de "dicas"
não conta como evidência.

## Critério

A ordem de prioridade é a do projeto: **frametime estável primeiro**, depois
latência, depois FPS médio. Perder FPS médio é aceitável se o frametime ficar
mais estável.

| Grupo | Métricas | Melhor |
|---|---|---|
| 1. Estabilidade | oscilação quadro a quadro, frametime p99, 1% low | menor, menor, maior |
| 2. Latência | CPU→tela média e p99 (entrada→fóton em jogo) | menor |
| 3. FPS | FPS médio | maior |

- **Oscilação quadro a quadro:** média de |ftᵢ − ftᵢ₋₁| dividida pela média
  dos dois quadros, em %. Mede o quanto o ritmo varia de um quadro para o
  seguinte (engasgo, tremido), sem depender de a cena ter fases mais pesadas.
- **Por API:** o primeiro grupo com diferença real (faixas sem sobreposição,
  3 sessões de cada lado, no mínimo) decide. Melhor e pior no mesmo grupo dá
  "misto".
- **Juntando as APIs:** melhora em pelo menos uma e nenhuma piora: **promover**.
  Melhora numa e piora (ou misto) noutra: **consultar** (decisão humana).
  Só piora: fora. Nada fora do ruído: fora, sem ganho medido.
- **Rejulgamento:** o candidato `sem-<regra>` mede o nv-tuner sem a regra.
  Ganho aqui quer dizer que a regra atrapalha, e a remoção vai para decisão
  humana; piora confirma a regra.

## Simulador

`nvt-sim` desenha a mesma cena em **Direct3D 11, Direct3D 12 e Vulkan**, com
quatro fases de um quarto da duração cada:

1. pesada e estável (GPU);
2. leve e estável (FPS alto, fila de frames);
3. **presa na CPU**: cerca de 4000 draw calls pequenas por quadro, cada uma
   trocando de shader e de constantes (custo do driver);
4. alternando pesada e leve a cada segundo (clocks e energia).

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

| Candidato | Setting | Valor | Hipótese |
|---|---|---|---|
| `threaded-optimization-on` | Threaded optimization (0x20C1221E) | On (padrão Auto) | Menos custo de driver na thread do jogo em cenas presas na CPU |
| `threaded-optimization-off` | Threaded optimization (0x20C1221E) | Off | O contrário: menos troca de contexto e frametime mais regular |
| `vulkan-present-dxgi` | Vulkan/OpenGL present method (0x20D690F8) | Prefer layered on DXGI Swapchain (padrão Auto) | Vulkan pelo caminho de apresentação do DXGI (flip independente) com ritmo mais regular |
| `lod-bias-clamp` | Texture filtering - Negative LOD bias (0x0019BB68) | Clamp (padrão Allow) | Mips menos detalhados quando o jogo pede LOD negativo: menos custo de amostragem |
| `af-otimizacoes-on` | Anisotropic filter e sample optimization (0x0084CD70, 0x00E73211) | On (hoje Off pela `baseline-filtragem-pela-aplicacao`) | Menos amostras anisotrópicas; com a filtragem em alto desempenho, pode não mudar nada |
| `ansel-off` | NVIDIA Predefined Ansel Usage (0x1035DB89) | Desligado | Sem o hook do Ansel no jogo |

Fora por enquanto:

- **Resizable BAR por perfil:** a GPU de medição (Turing) não tem rBAR.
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

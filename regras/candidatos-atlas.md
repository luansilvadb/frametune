# Candidatos do guia do AtlasOS

O guia de pós-instalação do AtlasOS manda o usuário configurar a NVIDIA à
mão ([drivers de GPU](https://atlasos.net/docs/essential-setup/drivers/gpu/)).
Cada item abaixo é só um **candidato**: vira regra `estavel` em `base.toml`
quando uma medição mostrar ganho em frametime, 1% low ou entrada→fóton.
Estar no guia do Atlas não conta como evidência.

O nv-tuner não mexe no que o Atlas já faz no Windows. A taxa de atualização
máxima e a faixa dinâmica completa, que o guia também pede, não estão nesta
lista: o app já as aplica pela janela (veja o README).

## Protocolo de medição

O mesmo das regras atuais:

- **Métricas:** oscilação quadro a quadro, frametime p99, 1% low,
  entrada→fóton (média e p99) e FPS médio, com PresentMon ou o FrameView, e
  o Reflex Latency Analyzer quando houver.
- **Prioridade:** frametime estável primeiro, depois latência, depois FPS
  médio (detalhes em [`candidatos-drs.md`](candidatos-drs.md#critério)).
- **Cena:** repetível (replay, benchmark interno ou rota fixa), de 60 s ou
  mais, sem gravação de tela.
- **Sessões:** no mínimo 3 com o valor atual e 3 com o candidato,
  alternadas, no mesmo boot e com o mesmo driver.
- **Ganho:** a diferença precisa ficar fora da faixa de variação entre
  sessões do mesmo valor. Sem isso, o candidato fica de fora.
- **Registro:** jogo, API, resolução, Hz, GPU (sem número de série), driver
  e resultado na `evidencia` da regra, sem dados pessoais.

## Medição automática

Tudo roda sem ninguém, com o simulador `nvt-sim`: uma cena 3D sempre igual
em DirectX 11, DirectX 12 e Vulkan, em tela cheia, sem limite de FPS e sem
V-Sync, com fase pesada, leve, presa na CPU e alternada (clocks); veja
[`candidatos-drs.md`](candidatos-drs.md#simulador). Num terminal de administrador, na
raiz do repositório, com o PresentMon em `local/presentmon/` e o nv-tuner
**ligado** (a base é o nv-tuner aplicado):

```powershell
cargo run --release -p nvt-medir -- auto                      # todos, nas 3 APIs
cargo run --release -p nvt-medir -- auto energia-global --rodadas 5 --apis dx11
```

O que acontece:

1. Confere o nv-tuner ligado e nenhum candidato ativo, e compila o simulador.
2. Roda uma sessão de aquecimento por API, descartada.
3. Em cada rodada e em cada API: uma sessão base e uma de cada candidato que
   vale nela, numa ordem que gira a cada rodada (a base sai no início, no
   meio e no fim). O candidato volta ao original logo depois, mesmo se a
   sessão der erro.
4. Grava tudo em `local/medicao/execucoes/<data-hora>/<api>/` (CSVs), com
   `meta.json` (commit, driver, GPU) e `relatorio.txt` na pasta da execução.
5. Compara cada candidato com a base em cada API, decide pela ordem
   estabilidade > latência > FPS juntando as APIs, e compara a base de cada
   API com a da execução anterior.
   Uma métrica pior com faixas separadas é **regressão**: rode `auto` depois
   de cada driver novo ou versão nova do nv-tuner.

Métricas: oscilação quadro a quadro, frametime p99, 1% low, latência
CPU→tela (média e p99), FPS médio e o tempo de criação dos shaders
(informativo). Só há veredito com pelo menos 3 sessões de cada lado e faixas
sem sobreposição; antes disso o relatório diz `Insuficiente`. Com 3 rodadas
e 60 s por sessão, uma execução completa de todos os candidatos nas três
APIs leva cerca de 2 horas com a tela ocupada.

O P-State 0 (fora de `auto todos`; só pelo nome) só vale depois de o driver reler o registro: o kit reinicia o
driver de vídeo (`pnputil /restart-device`) a cada troca, sem reiniciar o PC;
a tela pisca nesse momento.

### Medição manual (jogo)

Para confirmar um resultado num jogo de verdade:

```powershell
cargo run -p nvt-medir -- conferir                  # só lê
cargo run -p nvt-medir -- capturar                  # sessão "base" (jogo aberto, cena pronta)
cargo run -p nvt-medir -- ligar shader-cache-ilimitado
cargo run -p nvt-medir -- capturar                  # sessão do candidato ligado
cargo run -p nvt-medir -- voltar
cargo run -p nvt-medir -- relatorio
```

Reabra o jogo a cada troca: o driver lê o perfil quando o jogo abre.

## Candidatos

| # | Guia do Atlas | Hoje no nv-tuner | Setting (conferida no SDK da NVAPI ou no Profile Inspector) | Risco |
|---|---|---|---|---|
| 1 | Gerenciamento de energia "Prefer maximum performance" no perfil **global** | Só no perfil dos jogos competitivos | `energia` (0x1057EB71) = `desempenho_maximo` | Mais consumo e calor ocioso |
| 2 | Shader Cache Size **Unlimited** | Shader cache ligado, tamanho do driver | Shader disk cache maximum size (0x00AC8497) = 0xFFFFFFFF | Disco |
| 3 | Texture filtering - Quality **High performance** | Não grava | Texture filtering - Quality (0x00CE2691) = 20 | Visual (aceito: sem teto de qualidade) |
| 4 | Low Latency Mode **On** | **Ultra**, com medição (ver `baseline-baixa-latencia-ultra`) | `low_latency_cpl` = 1, `low_latency_enabled` = 0 e Maximum pre-rendered frames (0x007BA09E) = 1 | Nenhum |
| 5 | **P-State 0 forçado** | Não grava | `DisableDynamicPstate` = 1 na chave da classe de vídeo da NVIDIA + CUDA - Force P2 State (0x50166C5E) = 0 | Calor, consumo; nunca em notebook |

### Hipótese de cada um

1. **Energia global:** clock da GPU estável também em jogos fora da base
   competitiva. Hoje a evidência só cobre o perfil por jogo.
2. **Shader cache ilimitado:** menos engasgos por recompilação depois que o
   cache padrão enche (jogos grandes, muitas atualizações). O teste mede o
   frametime p99 nos primeiros minutos de uma partida, com o cache cheio.
3. **Texture filtering em High performance:** menos custo de filtragem.
   Em jogos com AF/TAA próprios, o ganho esperado é pequeno.
4. **On contra Ultra:** o guia do Atlas recomenda On. A medição atual deu
   Ultra melhor em jogo DX11 sem Reflex. Só muda se uma medição nova
   mostrar On melhor.
5. **P-State 0:** a GPU não cai para estados de energia menores entre
   frames. A própria NVIDIA não documenta isso, e o guia do Atlas diz que o
   ganho depende do jogo.

### Condições extras para o P-State 0 entrar

- Grava só na chave da classe de vídeo **da NVIDIA** (domínio do driver,
  não ajuste do Windows) e só pelo app, com o valor original guardado e o
  **Desfazer tudo** cobrindo.
- Bloqueado em notebook e em qualquer GPU sem refrigeração dedicada.
- Exige reinício, e a tela precisa dizer isso antes de aplicar.

## Resultado

Execução automática de 2026-12-02 no `nvt-sim` (DX11, 1920×1080, tela
cheia com flip independente), RTX 2060 SUPER, driver 621.40, commit
`c43ad01`; 3 sessões de 60 s de cada lado, alternadas. Mediana contra a
base (nv-tuner aplicado); "melhor" e "pior" só com faixas separadas.

| # | Candidato | Resultado no simulador | Decisão |
|---|---|---|---|
| 1 | Energia global | Tudo dentro do ruído (FPS +0,6%, CPU→tela +0,2%) | fora: sem ganho medido |
| 2 | Shader cache ilimitado | Tudo dentro do ruído (início dos shaders −5%, faixas sobrepostas) | fora: sem ganho medido |
| 3 | Filtragem de textura em alto desempenho | FPS +8,7%, frametime p99 −15,7%, CPU→tela média −8,2% e p99 −15,5% | **entrou** (`filtragem-alto-desempenho`) |
| 4 | Low Latency On | CPU→tela −47%, mas pelo limite de 1 frame pré-renderizado (veja abaixo) | fora: o Ultra completo é melhor |
| 4b | Ultra completo (Ultra + pre-rendered = 1) | CPU→tela média −47% e p99 −49%, 1% low +6%, FPS −2,1% | **entrou**: completa `baseline-baixa-latencia-ultra` |
| 5 | P-State 0 | FPS +2,9%, 1% low +11,2% (faixas quase encostadas), CPU→tela −2,3%; GPU fica no clock máximo mesmo parada | fora: ganho pequeno e no limite do ruído para um custo permanente de energia e calor |

**Low Latency.** A regra antiga ("Ultra") não gravava *Maximum pre-rendered
frames* = 1, e a fila de frames continuava funda. Com o limite, On e Ultra
ficam com a mesma latência; o Ultra perde menos FPS e tem 1% low melhor,
então a regra Ultra foi completada com o limite.

Entre duas execuções seguidas, sem nenhuma mudança, a base variou até 9% no
FPS (temperatura, estado do sistema). As comparações de candidato valem
dentro de uma execução; a comparação entre execuções é um alarme, a ser
confirmado com uma nova execução.

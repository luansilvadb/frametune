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

- **Métricas:** FPS médio, 1% low, frametime p99 e entrada→fóton (média e
  p99), com PresentMon ou o FrameView, e o Reflex Latency Analyzer quando
  houver.
- **Cena:** repetível (replay, benchmark interno ou rota fixa), de 60 s ou
  mais, sem gravação de tela.
- **Sessões:** no mínimo 3 com o valor atual e 3 com o candidato,
  alternadas, no mesmo boot e com o mesmo driver.
- **Ganho:** a diferença precisa ficar fora da faixa de variação entre
  sessões do mesmo valor. Sem isso, o candidato fica de fora.
- **Registro:** jogo, API, resolução, Hz, GPU (sem número de série), driver
  e resultado na `evidencia` da regra, sem dados pessoais.

## Candidatos

| # | Guia do Atlas | Hoje no nv-tuner | Setting (a conferir no catálogo) | Risco |
|---|---|---|---|---|
| 1 | Gerenciamento de energia "Prefer maximum performance" no perfil **global** | Só no perfil dos jogos competitivos | `energia` (0x1057EB71) = `desempenho_maximo` | Mais consumo e calor ocioso |
| 2 | Shader Cache Size **Unlimited** | Shader cache ligado, tamanho do driver | Shader Cache - Cache Size (0x00AC8497) = 0xFFFFFFFF | Disco |
| 3 | Texture filtering - Quality **High performance** | Não grava | Texture filtering - Quality (0x00CE2691) = 20 | Visual (aceito: sem teto de qualidade) |
| 4 | Low Latency Mode **On** | **Ultra**, com medição (ver `baseline-baixa-latencia-ultra`) | `low_latency_cpl` = 1 | Nenhum |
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

| # | Medido em | Resultado | Decisão |
|---|---|---|---|
| 1 | — | — | pendente |
| 2 | — | — | pendente |
| 3 | — | — | pendente |
| 4 | — | — | pendente |
| 5 | — | — | pendente |

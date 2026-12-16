# Dicas dentro do jogo

> **Abandonado em 16/12/2026.** O app não mexe em configuração de jogo
> ([`direcao.md`](direcao.md)). Este documento fica como registro da pesquisa.

**16/12/2026.** O FrameTune mostrava dicas por jogo
([`jogos.toml`](jogos.toml), campo `orientacoes`) para o usuário fazer no menu.
Ele passa a aplicar sozinho, no arquivo de configuração do jogo, o que passar;
o resto sai da janela.

Esta página registra as decisões do dono, a retriagem de cada dica pela
[régua de pesquisa](README.md#princípios) e o que se sabe para gravar em cada
jogo. A pesquisa foi feita na web, com algumas leituras num PC, sem alterar
nada: **nenhuma gravação foi testada**. Os relatórios completos ficam em
`local/pesquisa/jogo-j1.md` a `jogo-j5.md`, `dica-e1.md` a `dica-e4.md` e
`mapa-reflex.md` (fora do git). Os números entre colchetes remetem às
[fontes](#fontes).

## Decisões do dono (16/12/2026)

1. **Grava uma vez.** O app grava o valor e anota o que gravou. Se encontra a
   opção já no alvo (posta pelo usuário ou pelo padrão do jogo), anota assim
   mesmo, sem gravar. Se depois o arquivo tiver outro valor, entende como
   escolha do usuário e não mexe mais naquela opção daquele arquivo.
2. **Alcance da evidência.** Quando o mecanismo é o mesmo (Reflex, o mesmo
   SDK), a medição do recurso vale para todo jogo que o tem. Tela cheia vale
   por API. Limitador de FPS exige medição do próprio jogo.
3. **Conta ou servidor.** Jogo cuja configuração vem da conta ou do servidor e
   sobrescreve o arquivo local fica só com a dica.
4. **Formato desconhecido.** Se o app não reconhecer o formato do arquivo, não
   grava.
5. **Janela.** Mostra só o que falta o usuário fazer: a dica aplicada sai da
   lista e volta se o usuário mudar a opção.
6. **Desfazer tudo** volta só o que ainda está com o valor gravado pelo app.
7. **Reflex On entra por exceção** à régua, como o HAGS
   ([`hags-ligado`](candidatos-sistema.md#resultado-do-hags-1-12122026)). Ele
   reduz a latência, mas em parte dos jogos medidos o 1% low cai junto
   ([números](#a-troca-do-reflex-on)). Nesses casos, em ms, o ganho de latência
   é cerca de 10 vezes o que se perde no 1% low. A explicação provável é que o
   Reflex esvazia a fila de quadros e sobra menos folga para segurar um quadro
   lento. Pela mesma lógica de mecanismo (decisão 2), a piora também vale para
   todos os jogos: por isso é exceção, e não aprovação pela régua. **On +
   Boost fica fora.**
8. **Proibição** só conta quando é explícita sobre editar o arquivo de
   configuração: NetEase no Marvel Rivals [53] e Krafton no PUBG [54].
   Cláusula genérica de "software de terceiros" (Riot [58], Epic [59],
   Activision [60], Nexon [61]) não conta, porque o app grava, com o jogo
   fechado, o mesmo valor que o menu do jogo grava.
9. **Conferência antes** (substituída em 16/12/2026 pela decisão 11). Um jogo
   só passa a ser gravado depois de conferido num PC com o jogo: o usuário liga
   a opção no menu, compara-se o arquivo, o app grava e confere-se no menu. O
   primeiro é o CS2.
10. **Dicas de texto** também seguem a régua: o que não passou sai da janela, e
    fica só "Reflex On" nos jogos com Reflex.
11. **Entrada pela pesquisa.** Substitui a decisão 9, que fazia do dono o
    gargalo: ele não quer abrir e testar jogos. Um jogo entra pela pesquisa, com
    travas, e o app se corrige sozinho:
    - o app só mexe se o arquivo estiver no formato esperado e a linha existir
      com um valor conhecido;
    - o significado de cada valor (desligado, On, Boost) precisa de 2 fontes
      independentes, registradas neste documento;
    - quando o padrão do jogo já é On e o jogo deixa essa linha de fora, o app
      apaga a linha em vez de escrever o número, e deixa o arquivo como o
      próprio jogo deixa (no CS2 isso foi visto num PC real: com o Reflex em
      *Ativado*, o `cs2_video.txt` não tem a linha `setting.r_low_latency`).
      Vale para CS2, Deadlock, Dota 2 e VALORANT (no Deadlock e no Dota 2 a
      omissão é inferência). No Apex, no R6 Siege, no Fortnite e no THE FINALS o
      app troca o valor;
    - se o jogo rejeitar ou reescrever o valor, a regra do "do usuário"
      (decisão 1) desliga o ajuste sozinha.

    **Risco aceito:** se as duas fontes estiverem erradas sobre o significado de
    um número, o app pode ligar, por exemplo, o Boost em vez do On, o que custa
    um pouco de FPS sem quebrar nada. A pesquisa de significado dos valores
    (16/12/2026) fechou oito jogos, que entram por essa regra
    ([gravação por jogo](#gravação-por-jogo)).

### A troca do Reflex On

Reflex desligado → ligado. O tempo de quadro é 1000 ÷ 1% low.

| Teste | Latência (ms) | 1% low (FPS) | Quadro no 1% low (ms) |
|---|---|---|---|
| THE FINALS, RTX 5080, Back2Gaming [3] | 22,8 → 18,0 | 260,9 → 237,4 (−9 %) | 3,83 → 4,21 |
| Black Myth: Wukong, ComputerBase [2] | 65,1 → 50,0 | 54,7 → 50,3 (−8 %) | 18,28 → 19,88 |
| Hogwarts Legacy, ComputerBase [2] | 62,3 → 40,5 | 45,1 → 41,5 (−8 %) | 22,17 → 24,10 |

No mesmo teste da ComputerBase, Battlefield 6, Death Stranding 2 e Marathon
não mudaram no 1% low (no Death Stranding 2 a latência também não mudou); Dying
Light: The Beast caiu 3 % e Halo: Campaign Evolved, 4 % [2]. No THE FINALS, a
RTX 5070 Ti perdeu 6,7 % e a 5060 Ti, 5,7 % [3].

O limite de FPS e o V-Sync/G-SYNC não mudam a decisão: o limite automático do
Reflex só age com V-Sync + G-SYNC [11], que o app desliga
([`base.toml`](base.toml)).

## Veredito por dica

| Sub-dica | Veredito | Fontes | Motivo |
|---|---|---|---|
| **Reflex On** contra desligado (jogos com Reflex) | **exceção** (decisão 7): tem as medições a favor, mas há piora de 1% low | [1] [2] [3] [4] [5]; contra, [6] | A latência cai nas medições de testadores independentes, e o 1% low cai junto em parte dos jogos. O Digit viu o On 0,6 ms pior no THE FINALS, sem informar CPU, Windows nem rodadas |
| **On + Boost** contra On | não passa | [6] [7] [8] [9] [10] | Os resultados divergem (ganho grande, mínimo, nenhum, piora), com dados incompletos; a NVIDIA diz que o Boost custa um pouco de FPS |
| **Reduce Buffering** (Overwatch 2) | não passa | [12] | Nenhuma medição atual; a única com método é de 2021 |
| Tela cheia em vez de janela sem bordas, DX11 (CS2, VALORANT, League of Legends) | não passa | [13] [14] | Nenhuma medição a favor. No CS2 há um indício de piora, de método fraco [13], e um empate [14]; pela prática do projeto, piora sem método que baste não barra ([linha 65 dos ajustes do Windows](varredura-windows.md#retriagem-pela-régua-de-pesquisa-15122026)) |
| Tela cheia, DX12 (Fortnite) | não passa | [15] [16] [17] [18] | O D3D12 não tem tela cheia exclusiva [15]; os testes achados não informam Windows nem método |
| Tela cheia, Vulkan e OpenGL | não passa | — | Nenhuma medição |
| Desativar otimizações de tela inteira (contexto, não é dica) | não passa | [19] | Sem medição válida; a Microsoft diz que com elas o desempenho é, em média, igual ou melhor ([ajustes do Windows](varredura-windows.md), linhas 8 e 9) |
| V-Sync do jogo desligado, sem G-SYNC, DX11 (CS2, League of Legends, Rocket League) | não passa | [11] | Nenhuma medição atual isola o V-Sync do jogo; nenhuma mostra piora por desligar |
| V-Sync do jogo desligado, sem G-SYNC, DX12, Vulkan e OpenGL | não passa | — | Nenhuma medição |
| V-Sync do jogo desligado, com G-SYNC | não passa | — | Nenhum teste isola o V-Sync do jogo, e o app desliga o G-SYNC |
| Limitar o FPS num valor estável (`limitador_do_jogo`: CS2, League of Legends, Fortnite, Call of Duty, Rocket League, PUBG, Marvel Rivals, Deadlock, THE FINALS) | não passa | [21] [22] [23] [24] [25] | Nenhuma medição do limitador de nenhum desses jogos (decisão 2), e o valor depende da máquina. No THE FINALS a NVIDIA manda o contrário: sem limite, com o Reflex 2 [25] |
| Sem limite com Reflex (`sem_limite_com_reflex`: VALORANT) | não passa | [11] | Nenhuma medição com e sem limite; só o argumento geral da NVIDIA |
| `+fps_max` no EA app (`fps_max_launch_ea`: Apex) | não passa | [26] | Só uma pista de 2022, sem Windows nem método, contrária ao "sem limite" |
| `FPSLimit` com a CPU em 100 % (`fps_limit_cpu_100`: R6 Siege) | não passa | [27] | Orientação da Ubisoft de 2018, sem números, uma fonte só |
| Aumentar o limite padrão de 120 (`fps_max_padrao_baixo`: Dota 2) | não passa | — | Nenhuma medição de 120, 240 ou sem limite |
| One Frame Thread Lag desligado (`one_frame_thread_lag_off`: Rocket League) | não passa | [28] | Nenhuma comparação entre ligado e desligado; a tese só modela o efeito |
| Resolução adaptativa desligada (`resolucao_adaptativa_off`: Apex) | não passa | [29] | A única medição vai de leve contra desligar (20,9 → 22 ms), sem informar Windows, CPU nem repetições |
| Modo Performance (`modo_performance_opcional`: Fortnite) | não passa | [30] [31] [32] | Testes sem Windows, e alguns sem método; muda muito o visual e desliga o DLSS e os outros upscalers [32] |

### Limite de FPS: CS2 e VALORANT

O app mandava fazer o oposto nos dois: limitar no CS2, deixar sem limite no
VALORANT. **A evidência não sustenta tratar os dois de forma diferente:** os
dois têm Reflex e nenhum tem medição do próprio limitador. **A dica de limite
sai dos dois.**

O pouco que há sobre latência vai no sentido de não limitar: a NVIDIA diz que o
teto criado por V-Sync + Reflex dá latência um pouco maior que o FPS solto com
Reflex [11], e três pistas de CS2 apontam igual, todas com V-Sync ou G-SYNC no
meio [22] [23] [24]. A Valve recomenda o teto, mas como efeito de G-SYNC +
V-Sync + Reflex [21]. O Limite de FPS do FrameTune, no driver, continua valendo
para quem quer um teto; em testes de outros jogos, o limitador do driver teve
1% low pior que o do jogo [7] [9].

### V-Sync: o driver basta?

Sem a dica, sobra o V-Sync forçado desligado no driver. Não há fonte oficial de
que ele vença a opção do jogo: a NVIDIA manda desligar nos dois lugares [11].
Para Vulkan e OpenGL há a palavra de um desenvolvedor de que o driver vence
[20]; para DX11 e DX12, não há resposta.

## Gravação por jogo

Vale para o Reflex On. A entrada segue a decisão 11. **Entra** quer dizer que o
jogo passa por ela, com o significado dos valores registrado numa seção abaixo.
**Não entra** e **fora** querem dizer que o app não grava o Reflex: o jogo fica
só com a dica (o PUBG nem dica tem, porque não tem Reflex).

| Jogo | Arquivo e chave do Reflex | Veredito técnico | Motivo |
|---|---|---|---|
| CS2 | `<Steam>\userdata\<conta>\730\local\cfg\cs2_video.txt`: `setting.r_low_latency` [33] | entra (decisão 11) | Fora da Steam Cloud; [significado dos valores](#significado-dos-valores-no-cs2); arquivo visto num PC, sem a linha com o Reflex em Ativado ([detalhes](#detalhes-para-a-implementação)); a gravação não foi testada |
| Dota 2 | `<Steam>\userdata\<conta>\570\local\cfg\video.txt`: `setting.r_low_latency` [34] [82] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-dota-2), com o `2` de apoio mais fraco; a chave foi vista num arquivo publicado, não num PC |
| Deadlock | `<Steam>\userdata\<conta>\1422450\local\cfg\video.txt`: `setting.r_low_latency` [35] [36] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-deadlock); arquivo visto num PC, fora da Steam Cloud; acesso antecipado, o caminho já mudou uma vez |
| VALORANT | `%LOCALAPPDATA%\VALORANT\Saved\Config\<puuid>-<região>\Windows\RiotUserSettings.ini`, `[Settings]`: `EAresIntSettingName::NvidiaReflexLowLatencySetting` [37] [38] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-valorant); o Reflex fica só no PC, fora da nuvem da conta |
| Apex | `%USERPROFILE%\Saved Games\Respawn\Apex\local\settings.cfg`: `gfx_nvnUseLowLatency` e `gfx_nvnUseLowLatencyBoost` [40] [41] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-apex-legends); são duas chaves |
| Overwatch 2 | `%USERPROFILE%\Documents\Overwatch\Settings\Settings_v0.ini`, `[Render.13]`: `ReflexMode` [43] [44] | **não entra** | O significado de `0`, `1` e `2` não tem 2 fontes sólidas: uma cita só `0` e `1` [43], a lista completa só apareceu num arquivo de instruções para agente de IA [112], e quem grava `2` não diz o que é [44]. A sincronização pelo Battle.net também não está descartada |
| R6 Siege | `<Documentos>\My Games\Rainbow Six - Siege\<ID Ubisoft>\GameSettings.ini`, `[DISPLAY]`: `NVReflex` [45] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-rainbow-six-siege-x), com a segunda fonte mais fraca |
| Fortnite | `%LOCALAPPDATA%\FortniteGame\Saved\Config\WindowsClient\GameUserSettings.ini`: `LatencyTweak2` [46] [47] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-fortnite); o app não toca no `bLatencyTweak1` |
| Call of Duty | `%LOCALAPPDATA%\Activision\Call of Duty\players\s.1.0.cod26.txt`: `NvidiaReflex@…` [48] [49] [50] | **não entra** | A nuvem do próprio jogo (`ConfigCloudStorageEnabled`) pode sobrescrever o arquivo [50] [110] [111] |
| THE FINALS | `%LOCALAPPDATA%\Discovery\Saved\Config\WindowsClient\GameUserSettings.ini`: `NvReflexMode` [51] [52] | entra (decisão 11) | [Significado dos valores](#significado-dos-valores-no-the-finals); nenhum arquivo posterior ao Reflex 2 foi visto |
| Marvel Rivals | `%LOCALAPPDATA%\Marvel\Saved\Config\Windows\GameUserSettings.ini`: `bNvidiaReflex` | **fora** | A NetEase proíbe modificar `.ini` ligados à renderização [53] |
| PUBG | nenhuma chave de Reflex em 6 amostras [55] | **fora** | A Krafton proíbe editar `.ini` [54], e o PUBG não está na lista de Reflex da NVIDIA [56] |
| League of Legends | — | sem Reflex | — |
| Rocket League | — | sem Reflex | — |

### Como contar as fontes

Vale para as seções de significado dos valores.

- **Jogo:** strings do binário, menus, localização e comentários que o próprio
  jogo escreve. Várias peças do mesmo jogo contam como uma fonte só.
- **Terceiro:** ferramenta que lê ou grava o arquivo, ou observação de alguém no
  menu. A que declara ter copiado o menu do jogo não conta.
- **Limite:** não dá para provar que uma ferramenta que não declara a origem não
  se baseou no jogo. Onde a independência se apoia só nisso, está dito.
- Nenhum jogo foi aberto para essas seções. "Visto num PC" é leitura de arquivo.

### Significado dos valores no CS2

`setting.r_low_latency`: `0` desligado, `1` On, `2` On + Boost; o padrão é `1`.

- **Strings do binário do jogo** [33]: trazem os três valores, o que cada um
  significa e o padrão.
- **SrP-CFG** [76], ferramenta de terceiro que lê e grava o `cs2_video.txt`: o
  `media_config.cpp` (linha 127) liga `0`, `1` e `2` aos rótulos `video.off`,
  `video.on` e `video.boost`, que o `i18n.cpp` (linha 424) escreve como Off, On
  e On + Boost. É **independente das strings do binário** porque é o código de
  outra pessoa, com textos próprios, que não repetem os do jogo (a cvar diz
  `0 = off, 1 = on, 2 = NV-only, on + boost`). Limite: a ferramenta não declara
  de onde tirou o mapa.
- **Arquivos publicados:** dois `cs2_video.txt` mostram a chave gravada, um com
  `1` [75] e outro com `2` [74]. Eles não dizem o que os números significam.
- **Arquivo real visto num PC** (16/12/2026): com o Reflex em *Ativado*, a linha
  não está lá, o que bate com o On ser o padrão.

### Significado dos valores no Deadlock

- **Arquivo:** `<Steam>\userdata\<conta>\1422450\local\cfg\video.txt`.
- **Formato:** KeyValues em texto, raiz `"video.cfg"`, um par por linha. No
  arquivo visto num PC (`Version` 20), CRLF e sem BOM:

  ```
  "setting.r_low_latency"		"0"
  ```

- **Chave:** `setting.r_low_latency`.
- **Valores:** `0` desligado, `1` On, `2` On + Boost.
  - Jogo [35]: a cvar diz `0 = off, 1 = on, 2 = NV-only, on + boost`, e o menu
    (`popup_settings.xml`) mostra Disabled, Enabled e Enabled + Boost.
  - Terceiro [78]: o yewds-deadlock-optimizer, que grava o `video.txt`, descreve
    a chave como `0=Off 1=On 2=On+Boost`.
- **Independência:** é a ferramenta de outra pessoa, com texto próprio e sem
  origem declarada. O deadlock-mod-manager [79] traz o mesmo mapa, mas não
  conta: declara que copiou o menu do jogo.
- **Padrão e omissão:** o padrão é `1` (On). Que o jogo omita a linha no padrão
  é inferência pelo CS2: de 17 arquivos publicados [77], 13 trazem `"1"` escrito
  e só 1 não tem a linha. **O app apaga a linha.** Se o jogo a reescrever com
  `1`, o valor efetivo é o mesmo.
- **Nuvem:** não sobrescreve. O `remotecache.vdf` visto num PC não lista o
  `video.txt`.
- **Ressalvas:** o jogo está em acesso antecipado, e o caminho do arquivo já
  mudou uma vez [36].

### Significado dos valores no Dota 2

- **Arquivo:** `<Steam>\userdata\<conta>\570\local\cfg\video.txt`.
- **Formato:** KeyValues em texto, raiz `"video.cfg"`. Num arquivo publicado
  [82] (`Version` 0), CRLF e sem BOM:

  ```
  "setting.r_low_latency"		"0"
  ```

- **Chave:** `setting.r_low_latency`.
- **Valores:** `0` desligado, `1` On, `2` On + Boost.
  - Jogo [34]: a cvar diz `0 = off, 1 = on, 2 = NV-only, on + boost`, e o
    `dota_english.txt` traz Disabled, Enabled e Enabled + Boost (o layout do
    menu não está no espelho).
  - Terceiro [80]: o ArdysaModsTools lista `0` Off, `1` On e `2` On + Boost.
    Grava a cvar no `autoexec.cfg`, não no `video.txt`.
  - Terceiro [81]: o pulse-pc lê e grava a chave no `video.txt` dos jogos
    Source 2, Dota 2 incluído: `0` desligado, `1` ligado. Não mapeia o `2`.
- **Independência:** duas ferramentas de autores diferentes, sem origem
  declarada. **O `2` tem o apoio mais fraco:** a cvar e uma ferramenta que grava
  outro arquivo. Isso não tem efeito prático, porque o app não grava o `2`:
  apagar a linha deixa o padrão, On.
- **Padrão e omissão:** o padrão é `1` (On). A omissão da linha é inferência.
  **O app apaga a linha.**
- **Nuvem:** não sobrescreve. Duas listas `remotecache.vdf` publicadas do Dota 2
  [83] não citam o `video.txt`.
- **Ressalvas:** o arquivo nunca foi visto num PC na pesquisa.

### Significado dos valores no VALORANT

- **Arquivo:**
  `%LOCALAPPDATA%\VALORANT\Saved\Config\<puuid>-<região>\Windows\RiotUserSettings.ini`,
  uma pasta por conta e região. A última conta está em
  `Config\Windows\RiotLocalMachine.ini`, `[UserInfo] LastKnownUser` [39].
- **Formato:** INI, seção `[Settings]`. Numa amostra publicada [89]
  (`LocalSettingsVersion=6`), CRLF e sem BOM:

  ```
  EAresIntSettingName::NvidiaReflexLowLatencySetting=2
  ```

- **Chave:** `EAresIntSettingName::NvidiaReflexLowLatencySetting`.
- **Valores:** `0` desligado; **sem a linha**, On (`1`); `2` On + Boost.
  - ValorantCM [85]: escolheu cada opção no menu (versão 13.11, 04/12/2026) e
    releu o arquivo: Off grava `0`, On apaga a chave, On + Boost grava `2`.
  - iMA-Switcher [86]: oferece Off, On e On + Boost; grava `0` e `2`, remove a
    linha para On e lê a ausência como On.
  - gaming-optimizer [87]: `0` off, `1` on, `2` boost.
  - unknownutility [88]: `1` é On sem Boost e `2`, On + Boost; diz que os
    valores foram colhidos de perfis reais.
- **Independência:** o ValorantCM observou no jogo. O iMA-Switcher e o
  unknownutility são de setembro de 2026, anteriores a esse teste.
- **Padrão e omissão:** o padrão é On, e o jogo omite a linha. **O app apaga a
  linha.**
- **Nuvem:** não sobrescreve o Reflex, que é chave local [85]: apagada a pasta
  da conta, as opções da nuvem voltaram e as locais caíram no padrão. Só essa
  fonte testou.
- **Ressalvas:** o iMA-Switcher [86] e o pulse-pc [81] falam em a nuvem
  sobrescrever o arquivo, sem separar as chaves. Se o jogo reescrever o valor, a
  decisão 1 desliga o ajuste.

### Significado dos valores no Apex Legends

- **Arquivo:** `%USERPROFILE%\Saved Games\Respawn\Apex\local\settings.cfg`, um
  por usuário do Windows. A pasta "Jogos Salvos" se acha pela API de pastas
  conhecidas.
- **Formato:** linhas `nome "valor"`, sem BOM; parte das amostras tem CRLF e
  parte, LF [94]:

  ```
  gfx_nvnUseLowLatency "1"
  gfx_nvnUseLowLatencyBoost "0"
  ```

- **Chaves:** `gfx_nvnUseLowLatency` e `gfx_nvnUseLowLatencyBoost`.
- **Valores:**

  | Menu | `gfx_nvnUseLowLatency` | `gfx_nvnUseLowLatencyBoost` |
  |---|---|---|
  | Desligado | `"0"` | `"0"` |
  | On | `"1"` | `"0"` |
  | On + Boost | `"1"` | `"1"` |

  - R5 Flowstate [91], reimplementação da comunidade: o menu tem Off, On e
    On + Boost, e o script grava exatamente os três pares. Os vários
    repositórios são espelhos e contam como uma fonte.
  - mxtools [92] [41], ferramenta que lê e grava o `settings.cfg`: "Nvidia
    Reflex" e "NVIDIA low-latency boost", cada uma em `0` ou `1`.
  - NVIDIA, pela imprensa [90]: nas opções de inicialização,
    `+gfx_nvnUseLowLatency 0` desliga e `1` liga. Cobre só a primeira chave
    (outubro de 2020).
- **Independência:** a reimplementação do menu, a ferramenta e a orientação da
  NVIDIA são de autores diferentes. Limite: o menu do Apex atual preenche a
  lista por código [93], e o par não foi visto numa definição do jogo atual.
- **Padrão e omissão:** o padrão é `1` e `0`, e o jogo **não omite** as linhas:
  em 30 arquivos achados por outras chaves [77], 27 têm as duas, 10 deles no
  padrão. Dos 3 sem elas, 2 são de 2019, antes do Reflex, e 1 (2023) fica sem
  explicação. Os 27 só trazem os três pares da tabela. **O app troca o valor.**
- **Nuvem:** não sobrescreve. A Steam Cloud sincroniza só
  `Respawn/Apex/profile/*.cfg` [84], e um script de terceiro diz que `local\`
  nunca sobe [95]. Para o EA app, só essa segunda fonte.
- **Ressalvas:** como são duas chaves (On e Boost), o app só mexe se as duas
  linhas estiverem lá, cada uma com `0` ou `1`, e grava as duas juntas. A opção
  de inicialização `+gfx_nvnUseLowLatency` provavelmente vale mais que o arquivo
  (inferência).

### Significado dos valores no Rainbow Six Siege X

- **Arquivo:**
  `<Documentos>\My Games\Rainbow Six - Siege\<ID da conta Ubisoft>\GameSettings.ini`,
  um por conta. Não há registro conhecido de qual conta está logada.
- **Formato:** INI com comentários `;`, sem BOM, CRLF. De uma amostra [96] (o
  `…` marca linhas omitidas):

  ```
  [DISPLAY]
  …
  ;NVReflex. 0 : Disable, 1 : ReflexOn, 2 - ReflexWithBoost
  …
  NVReflex=2
  ```

- **Chave:** `NVReflex`, em `[DISPLAY]`.
- **Valores:** `0` desligado, `1` On, `2` On + Boost.
  - Jogo: o comentário que ele mesmo escreve no arquivo [96] e a mesma string no
    executável [97]. São uma fonte só.
  - Terceiro [98]: o r6-settings-manager mostra "NVIDIA Reflex" com `0` Off,
    `1` On e `2` On + Boost.
- **Independência, e a fraqueza dela:** a ferramenta também lê o arquivo
  comentado, então a independência depende de o autor ter conferido no menu do
  jogo. Ele declara isso para a **maioria** das listas ("Most lists and scales
  are checked against the game menu") e não diz que a do Reflex é uma delas. É
  uma segunda fonte fraca, registrada como tal.
- **Padrão e omissão:** o padrão é desconhecido. A linha aparece com `0`, `1` e
  `2`, então nenhum dos três é omitido (inferência); os 2 arquivos achados sem
  ela são de 2018, antes do Reflex [77]. **O app troca o valor.**
- **Nuvem:** não sobrescreve (inferência). O jogo não usa o Auto-Cloud da Steam
  [84], e a nuvem da Ubisoft guarda `savegames`, não este arquivo [27] [99].
- **Ressalvas:** há um arquivo por conta Ubisoft. A Ubisoft já ensinou a editar
  o arquivo [27].

### Significado dos valores no Fortnite

- **Arquivo:**
  `%LOCALAPPDATA%\FortniteGame\Saved\Config\WindowsClient\GameUserSettings.ini`,
  um por usuário do Windows.
- **Formato:** INI do Unreal. Há linhas sem `=`, então se edita só a linha da
  chave. Há amostras com CRLF e com LF, e a amostra [47] começa com BOM; o que
  houver se preserva. Dela:

  ```
  [/Script/FortniteGame.FortGameUserSettings]
  …
  LatencyTweak2=2
  ```

- **Chave:** `LatencyTweak2`.
- **Valores:** `0` desligado, `1` On, `2` On + Boost.
  - gaming-optimizer [87]: `0 No, 1 Sí, 2 Sí + potenciar (visto en el menú del
    juego)`.
  - fortnite-settings-updater [100]: as opções Off, On e On + Boost de "NVIDIA
    Reflex Low Latency" gravam `0`, `1` e `2`.
  - Fortnite-Settings-Manager [101] e IcyTweaker [102]: o mesmo mapa. O
    IcyTweaker diz ter lido um arquivo real em On + Boost e pede verificação.
  - O dump do SDK [103] confirma a chave (`int LatencyTweak2`), não os nomes.
- **Independência:** o gaming-optimizer declara observação no menu, e o
  fortnite-settings-updater é de 2024, com tela e rótulos próprios.
- **Padrão e omissão:** o padrão é desconhecido. A linha aparece com `0`, `1` e
  `2`, então nenhum dos três é omitido (inferência). Em 27 arquivos achados por
  outras chaves [77], 7 não têm nenhuma chave de latência: são modelos embutidos
  em programas ou trechos (inferência). **O app troca o valor**; sem a linha,
  não grava.
- **Nuvem:** o registro de opções da conta (`FortClientSettingsRecord`) não tem
  campo de latência [103], então o Reflex é local (inferência). O dump é de
  janeiro de 2023.
- **Ressalvas:** o app **não toca no `bLatencyTweak1`**, que não é o par do
  Boost (inferência). Uma fonte o chama de "Latency Markers" [104], e dos 39
  arquivos completos publicados com `LatencyTweak2` em `1` ou `2` e essa linha,
  35 têm `False` [77]. Um guia diz que ela precisa ser `True` [46] (a página não
  abriu na releitura, 403). Se o guia estiver certo, a gravação não terá efeito.

### Significado dos valores no THE FINALS

- **Arquivo:**
  `%LOCALAPPDATA%\Discovery\Saved\Config\WindowsClient\GameUserSettings.ini`, um
  por usuário do Windows. A versão do app Xbox usaria `WindowsGDKClient`
  (inferência).
- **Formato:** INI do Unreal. De uma amostra de 04/2026 [107], CRLF e sem BOM:

  ```
  [/Script/EmbarkUserSettings.EmbarkGameUserSettings]
  EmbarkVersion=6
  NvReflexMode=Enabled
  ```

- **Chave:** `NvReflexMode`.
- **Valores:** `Disabled` desligado, `Enabled` On, `EnabledPlusBoost`
  On + Boost.
  - Binário [105]: a chave é do tipo `EUStreamlineReflexMode`, com
    `Disabled = 0`, `Enabled = 1` e `EnabledPlusBoost = 2` (dump de outubro de
    2023).
  - Arquivos reais com os três textos [106] [107] [108].
  - Menu, transcrito pela wiki da comunidade [109]: "Nvidia reflex low latency:
    On, Off, On + Boost".
- **Independência:** o dump vem do binário; os arquivos e a wiki são de outras
  pessoas e mostram os mesmos três estados. Os próprios nomes dizem o que cada
  valor faz.
- **Padrão e omissão:** o padrão é desconhecido. Os três textos aparecem
  escritos, então nenhum é omitido (inferência, com só três arquivos). **O app
  troca o valor.**
- **Nuvem:** não sobrescreve (inferência). O jogo não usa o Auto-Cloud da Steam
  [84] e não declara sincronizar vídeo.
- **Ressalvas:** nenhum arquivo posterior ao Reflex 2 (10/12/2026) foi visto. A
  NVIDIA trata Low Latency e Frame Warp como opções separadas [25], e a amostra
  de abril já tem uma linha `ReflexLatewarpMode` à parte [107]. Se a chave tiver
  mudado, a trava impede a gravação (salvo se a antiga ficar no arquivo, sem
  efeito).

### Detalhes para a implementação

Vêm da pesquisa e, salvo onde diz "visto num PC", não foram conferidos em
máquina. "Sugestão" é ideia dela, sem decisão do dono.

**Em todos**

- Os jogos regravam o próprio arquivo (ao abrir, ao mudar uma opção ou ao
  sair): gravar só com o jogo fechado.
- Sugestão: trocar só o valor, preservando fim de linha, codificação e o resto
  do arquivo; não criar arquivo que não existe; não mexer em arquivo marcado
  como somente leitura.
- Decidido: o alvo é o Reflex On, e o app troca On + Boost por On na primeira
  vez, como troca o desligado. O Boost não tem evidência de ganho, e a NVIDIA
  diz que ele custa um pouco de FPS ([veredito por dica](#veredito-por-dica)).
  É como o HAGS, ligado mesmo se o usuário o tinha desligado. Se o usuário
  voltar a pôr o Boost, o app respeita (decisão 1).

**CS2, Dota 2 e Deadlock (Source 2)** [33] [34] [35]

- `r_low_latency`: `0` desligado, `1` ligado, `2` ligado + Boost; o padrão é
  `1`.
- O arquivo é KeyValues em texto (no Deadlock visto, CRLF e sem BOM).
- **Visto num PC real (16/12/2026):** no CS2, com o Reflex em *Ativado* (On, o
  padrão), o `cs2_video.txt` **não tem** a linha `setting.r_low_latency`: o jogo
  omite a opção que está no padrão. Por isso, para pôr o On, o app apaga a
  linha em vez de gravar `1` (decisão 11; a gravação não foi testada).
- Regra do app, para toda opção: o **valor efetivo** é o da linha ou, sem a
  linha, o padrão, e é ele que se compara.
  - No alvo: a dica some e não há o que gravar.
  - Escolha do usuário: efetivo diferente do gravado. A linha sumir com o padrão
    igual ao gravado não é.
  - Desfazer, com o efetivo ainda igual ao gravado: volta ao anterior. Tira a
    linha que não existia; troca o valor; se a linha saiu (apagada pelo app ou
    pelo jogo), insere antes do `}`, no estilo do arquivo. Se o anterior já é o
    valor em uso, não grava.
  - Para gravar o alvo, o app não insere linha.
- O `video.txt` é regerado quando a Valve sobe o número de versão dele (17 no
  CS2, 20 no Deadlock). No CS2, o padrão de `setting.r_low_latency` é `1`
  (On): quando o jogo regera o `cs2_video.txt`, o valor volta ao alvo, e o app
  não lê isso como escolha do usuário.
- Sugestão **não adotada**: anotar também `Version`, `VendorID` e `DeviceID`;
  se mudaram, a diferença veio do jogo. No CS2 não há necessidade, pelo item
  acima.
- Conta ativa: pasta da Steam em `HKCU\Software\Valve\Steam`, `SteamPath`. Com
  a Steam aberta, `ActiveProcess\ActiveUser` (não testado); fechada, ele fica
  `0`, e vale o `config\loginusers.vdf` (pasta em `userdata` = SteamID64 −
  76561197960265728). A anotação do app é por conta.

**VALORANT** [37] [38] [39]

- `0` desligado, chave ausente = On (padrão), `2` On + Boost.
- O jogo **apaga as chaves no valor padrão**: comparar o valor efetivo, não o
  texto. Só há o que mudar quando a chave está em `0` ou `2`, e para voltar a On
  o app tira a linha
  ([significado dos valores](#significado-dos-valores-no-valorant)).
- Há uma pasta por conta e região. A última conta está em
  `Windows\RiotLocalMachine.ini`, `[UserInfo] LastKnownUser`.

**Apex** [40] [41] [42]

- On é `gfx_nvnUseLowLatency "1"`; o Boost é outra chave
  (`gfx_nvnUseLowLatencyBoost`). O padrão é `1` e `0`.
- Um conjunto de arquivos por usuário do Windows. Achar "Jogos Salvos" pela API
  de pastas conhecidas.
- A opção de inicialização `+gfx_nvnUseLowLatency` provavelmente vale mais que
  o arquivo (inferência).

**Overwatch 2** [43] [44]

- `reflex_on` e `reflex_on_boost` são **a mesma chave**. O que `0`, `1` e `2`
  significam não tem 2 fontes sólidas: o app não grava.
- Opção no padrão pode não estar no arquivo (inferência). Sem a linha, o app
  não mexe (decisão 11).
- Se a seção `[Render.13]` mudar de número, não gravar. Achar "Documentos" pela
  API de pastas conhecidas (o OneDrive costuma redirecionar).

**R6 Siege** [45]

- `0` desligado, `1` On, `2` On + Boost.
- Há um arquivo por conta Ubisoft e nenhum registro conhecido de qual está
  logada. Sugestão: tratar cada pasta por si (em PC compartilhado, muda também
  as outras contas).

**Fortnite** [46] [47]

- `0`, `1` e `2` aparecem em arquivos, e o significado está
  [acima](#significado-dos-valores-no-fortnite).
- Um arquivo por usuário do Windows, com linhas sem `=`: editar linha a linha,
  sem reescrever o INI.

**Call of Duty** [48] [49] [50]

- A linha é `NvidiaReflex@0;33761;11445 = Enabled + boost // one of Disabled,
  Enabled, Enabled + boost`. Casar pelo nome antes do `@`; o sufixo `codNN` do
  arquivo muda a cada título.
- O arquivo tem `ConfigCloudStorageEnabled`; não se sabe qual cópia ganha. As
  fontes divergem sobre a pasta na Steam (há quem diga Documentos).

**THE FINALS** [51] [52]

- `Disabled`, `Enabled` ou `EnabledPlusBoost`, na seção
  `[/Script/EmbarkUserSettings.EmbarkGameUserSettings]`, com `EmbarkVersion=6`
  e `Version=5`.
- O arquivo mais novo lido é de abril de 2026. A versão do app Xbox usaria a
  pasta `WindowsGDKClient` (inferência).

## Correções do catálogo

O que a pesquisa achou de errado ou pôde confirmar em
[`jogos.toml`](jogos.toml), como ele estava antes desta retriagem.

| Jogo | O catálogo dizia | A pesquisa achou | Fontes |
|---|---|---|---|
| Dota 2 | `reflex = false` | Tem Reflex desde novembro de 2022 | [56] [57] |
| PUBG | `reflex = true`, pela lista da NVIDIA | Não está na lista, e não há chave de Reflex nas amostras (confiança média-alta; conferir no menu) | [55] [56] |
| Apex | `anticheat = "eac"` | Trocou o Easy Anti-Cheat pelo EA Javelin em 29/09/2026; `anticheat_kernel = true` continua | [62] |
| THE FINALS | `anticheat = "eac"` | Denuvo Anti-Cheat, com distribuição gradual anunciada na Season 8 (10/09/2025); o suporte ainda citava o EAC em 02/2026 | [63] [64] |
| Deadlock | `anticheat = "vac"` | A loja não declara VAC; o jogo tem anticheat próprio, anunciado em 26/09/2024 | [65] [66] |
| Call of Duty | — | O título atual é o Modern Warfare 4 (outubro de 2026) | [48] [50] |
| Call of Duty | `cod.exe` a confirmar | Segue a confirmar: há apoio a `cod.exe`, e um guia lista `cod26-cod.exe` | [48] [50] |
| CS2, Dota 2 | `cs2.exe`, `dota2.exe` | Confirmados nos arquivos dos jogos | [33] [34] |
| Deadlock | `deadlock.exe` a confirmar | Confirmado | [35] |
| Marvel Rivals | `Marvel-Win64-Shipping.exe` e kernel a confirmar | Confirmados: o nome no FAQ e num PC, o driver de kernel num PC | [67] |
| Apex | `r5apex_dx12.exe` a confirmar | Confirmado por terceiros; o `r5apex.exe` não abriria mais | [68] |
| R6 Siege | `RainbowSix_BE.exe` a confirmar | Confirmado por fontes, não em máquina | [69] |
| Overwatch 2 | `Overwatch.exe` | Confere; `anticheat_kernel = false` segue a confirmar | [70] |
| Overwatch 2 | nome | Voltou a se chamar "Overwatch" em 02/2026 (só o nome) | [73] |
| VALORANT | `vgc.exe` roda desde o boot | Não em todo PC: desde 24/06/2026 há o Vanguard On-Demand, opcional, que só roda com o jogo aberto (fontes secundárias) | [71] [72] |

## Fontes

Acesso em 16/12/2026.

### Reflex e Reduce Buffering

1. ComputerBase, CS2 (27/05/2024):
   https://www.computerbase.de/artikel/grafikkarten/counter-strike-2-amd-anti-lag-2-vs-nvidia-reflex-latenz-benchmark-test.88268/
   — latência com LDAT, RTX 4080 Super e 4070; 19,5 → 15,3 ms em UHD, sem ganho
   em FHD. Windows não informado.
2. ComputerBase, 7 jogos (14/08/2026):
   https://www.computerbase.de/artikel/grafikkarten/reflex-anti-lag-2-xell-benchmark-vergleich.98595/seite-2
   — latência (LDAT), FPS e 1% percentil, RTX 5060 Ti. CPU, Windows e rodadas
   não informados.
3. Back2Gaming, THE FINALS (10/12/2026):
   https://www.back2gaming.com/review/nvidia-reflex-2-tested-frame-warp-the-finals/
   — latência (LDAT), FPS e 1% low, RTX 5080, 5070 Ti e 5060 Ti, Windows 11.
4. 超能网 no SMZDM, THE FINALS:
   https://post.smzdm.com/p/axk6dgr2/
   — latência do PC, RTX 5080, 5070 e 5060 Ti, Windows 11; 32,6 → 17,4 ms na
   5080.
5. GamersNexus, Rainbow Six Siege (13/02/2024):
   https://gamersnexus.net/gpus/nvidia-geforce-rtx-4070-super-review-benchmarks-vs-rtx-4070-rx-7800-xt-more
   — latência (LDAT), RTX 4070 Super; 19,3 → 18,0 ms.
6. Digit, THE FINALS:
   https://www.digit.in/features/gaming/nvidia-reflex-2-tested-in-the-finals-frame-warp-cut-pc-latency-by-31-5-74-per-cent.html
   — latência do PC, RTX 4060: desligado 25,2, On 25,8, On + Boost 24,8 ms
   (valores tirados das diferenças do texto).
7. XDA, Forza Horizon 6 (07/09/2026):
   https://www.xda-developers.com/everyone-has-a-different-formula-for-capping-frame-rate-so-i-tried-all-of-them/
   — On → On + Boost: 60,5 → 49,7 ms, 1% low 51,7 → 48,5; também compara
   limitadores. Windows e rodadas não informados.
8. Neoteros (05/04/2026):
   https://yasaibt.hatenablog.com/entry/Reflex-boost
   — overlay do NVIDIA App, RTX 5070; com Boost o Battlefield 6 piorou (6,3 →
   10,6 ms de render) e o Overwatch 2 não mudou. Blog pessoal.
9. Wccftech (22/01/2026):
   https://wccftech.com/how-fps-limiters-impact-gameplay-a-guide/
   — Cyberpunk 2077, RTX 4090, Windows 11: Boost sem diferença; a 120 FPS, 1%
   low de 102,7 no limitador do jogo e 92,3 no do driver.
10. NVIDIA, Reflex no CS2 (27/09/2023):
    https://www.nvidia.com/en-us/geforce/news/counter-strike-2-released-featuring-nvidia-reflex/
    — sem medição; o Boost custa um pouco de FPS.
11. NVIDIA, guia de latência (01/10/2020):
    https://www.nvidia.com/en-us/geforce/guides/system-latency-optimization-guide/
    — sem números; o teto de V-Sync + Reflex, e desligar o V-Sync também no
    jogo.
12. klasbo, GamePerfTesting (22/03/2021):
    https://github.com/klasbo/GamePerfTesting/blob/master/text/02-reflex.md
    — Reduce Buffering no Overwatch; sem hardware nem Windows.

### Tela cheia e V-Sync

13. Skin.Club, teste de Denis Labuda (16/08/2025):
    https://community.skin.club/en/news/cs2-fullscreen-vs-fullscreen-windowed-fps-test
    — CS2, RTX 5070 Ti, Windows 11: FPS menor em tela cheia; ferramenta e
    rodadas não declaradas.
14. 9Erza, CS2 Optimization Guide (04/2026):
    https://github.com/9Erza/CS2-Optimization-Guide
    — CS2, RX 9070 XT, CapFrameX: empate (899,1 e 906,9 FPS).
15. Microsoft Learn, swap chains do Direct3D 12:
    https://learn.microsoft.com/en-us/windows/win32/direct3d12/swap-chains
    — documentação: o D3D12 não tem tela cheia exclusiva.
16. PCWorld (14/03/2025):
    https://www.pcworld.com/article/2618229/fullscreen-vs-borderless-why-i-stopped-tripping-on-the-gaming-mode-question.html
    — Cyberpunk 2077: 77,6 e 77,2 FPS; sem Windows nem método.
17. Digital Trends (08/09/2024):
    https://digitaltrends.com/?p=3698684
    — FPS em vários jogos; o gráfico não carregou.
18. HDT Project (09/09/2024):
    https://www.hdt-project.org/?p=97608
    — FPS em 4 jogos; sem hardware, Windows nem método.
19. Microsoft, Demystifying Fullscreen Optimizations (17/12/2019):
    https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/
    — com as otimizações, o desempenho é em média igual ou melhor.
20. RPCS3, issue #16516:
    https://github.com/RPCS3/rpcs3/issues/16516
    — comentário de desenvolvedor: no Vulkan e no OpenGL o driver vence o
    pedido do programa.

### Limite de FPS e dicas de um jogo só

21. Valve, recomendações de vídeo do CS2 (25/06/2024):
    https://help.steampowered.com/en/faqs/view/418E-7A04-B0DA-9032
    — sem números; G-SYNC + V-Sync + Reflex limitam o FPS.
22. GameGPU, CS2 (25/07/2026), pista:
    https://en.gamegpu.com/news/igry/nvidia-reflex-proigryvaet-razblokirovannomu-fps-po-zaderzhke-vvoda-v-counter-strike-2
    — 6,65 ms sem limite e 9,22 ms com V-Sync + Reflex; sem método.
23. 9th Impact (13/08/2026), pista:
    https://9thimpact.com/variable-refresh-rate/
    — CS2: 6,2 ms sem limite e 7,1 ms com G-SYNC + V-Sync + Reflex.
24. Thour no X (07/2024), pista (**não abriu**; só resumo de busca):
    https://x.com/ThourCS2/status/1808901406868582438
    — CS2: 9,40 ms só com Reflex e 10,17 ms com G-SYNC e teto.
25. NVIDIA, Reflex 2 no THE FINALS (09/12/2026):
    https://www.nvidia.com/en-us/geforce/news/reflex-2-the-finals-pc-latency-optimization-guide/
    — manda deixar o limite de FPS em "Unlimited".
26. AlphaAgent no note.com (12/04/2022), pista:
    https://note.com/alphaagentjp/n/n1855f36b04f3
    — Apex: teto de 180 com cerca de 1,4 ms a menos que sem limite.
27. Ubisoft, uso de 100 % da CPU (23/05/2018):
    https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates/7MPHeuO6hPcy49Mdc3rbDg/100-cpu-usage
    — orienta o `FPSLimit`; sem números.
28. Timo Hoth, dissertação de mestrado (2022):
    https://rocketscience.fyi/public/Timo%20Hoth%20-%20Effects%20of%20induced%20latency%20on%20performance%20and%20perception%20in%20video%20games.pdf
    — latência no Rocket League para calibrar um modelo; não compara o
    `OneFrameThreadLag`.
29. TechTeamGB, Apex (18/03/2024):
    https://techteamgb.co.uk/2024/03/18/apex-legends-latency-and-settings-guide-the-best-settings-for-performance-lag/
    — latência com OSRTT: 20,9 ms com alvo 60 e 22 ms desativado.
30. FortniteNerds (15/10/2026):
    https://fortnitenerds.com/hardware/
    — FPS e latência por modo; sem Windows.
31. Xilly (04/09/2026):
    https://www.xilly.net/blog/fortnite-dx11-vs-dx12-performance-mode
    — FPS do Performance DX12 contra o DX11 antigo; sem Windows nem método.
32. ProSettings, GPUs para Fortnite:
    https://prosettings.net/guides/fortnite-gpu/
    — FPS estimado, sem método; o modo Performance desliga recursos e
    upscalers.

### Arquivos, chaves e proibições

33. GameTracking-CS2:
    https://github.com/SteamDatabase/GameTracking-CS2
    — arquivos do jogo: chaves, versão do `video.txt`, executável. Significado
    dos valores: `DumpSource2/convars.txt`, `settings_video.xml` e
    `csgo_english.txt` (commit `02649c8c`).
34. GameTracking-Dota2:
    https://github.com/SteamDatabase/GameTracking-Dota2
    — o mesmo, do Dota 2: `DumpSource2/convars.txt` e `dota_english.txt` (commit
    `397eee03`).
35. GameTracking-Deadlock:
    https://github.com/SteamDatabase/GameTracking-Deadlock
    — o mesmo, do Deadlock: `DumpSource2/convars.txt` e `popup_settings.xml`
    (commit `f01138fa`).
36. Grimoire, PR #452 (comunidade):
    https://github.com/Slush97/grimoire/pull/452
    — o Deadlock passou a ler o `video.txt` de `userdata`.
37. ValorantCM, catálogo de chaves (terceiro):
    https://raw.githubusercontent.com/ItzRxg3/ValorantCM/main/research/settings/catalog.json
    — chaves, padrões e o que é local.
38. ValorantCM, notas dos testes:
    https://raw.githubusercontent.com/ItzRxg3/ValorantCM/main/research/settings/notes.md
    — o jogo apaga chaves no padrão; o que volta da nuvem.
39. Script que lê `LastKnownUser`:
    https://github.com/Chandlerblaid/Ultrawide_fps_resizes/blob/master/valorant_window_resize.au3
40. Apex, amostra de `settings.cfg`:
    https://github.com/mimikun/dotfiles/blob/ec0d94a29a0c3a6196979a6fad343bbb2139cbde/game_settings/Apex_Legends/settings.cfg
41. Apex, lista de cvars e padrões:
    https://github.com/xmx-emm/mxtools/blob/37e77dcff539dac06bb288721f2e27de41d46fa6/docs/APEX_J40_PARAMETERS.md
42. Apex, opções de inicialização (09/2026):
    https://note.com/kaaariyaaa/n/n33e7d5db456d?hl=en
43. Overwatch, script que usa `ReflexMode` 0 e 1:
    https://github.com/Vektor010/axis/blob/c9b0ea88fb9e53e34c3ea13cbd6c0e17323c6805/scripts/NV-OW-Tool.ps1
44. Overwatch, otimizador que grava `ReflexMode` 2:
    https://github.com/PQueirozDev/Optimizer/blob/6bb658e2fdb9d62153115ba5bc627557e46cbb24/PQueirozOptimizer/Services/GameConfigService.cs
45. R6 Siege, amostra de `GameSettings.ini`:
    https://github.com/VincentMenzel/siege-config-tracker/blob/59e82408d23c1b381b1233d6f28712b04e3a673a/sample/GameSettings.ini
46. Fortnite, guia do `GameUserSettings.ini`:
    https://games.gg/fortnite/guides/fortnite-gameusersettings-ini-hidden-config-settings/
47. Fortnite, amostra de arquivo:
    https://github.com/wispurn/Fortnite-Optimized-Settings/blob/main/GameUserSettings.ini
48. Call of Duty, guia do MW4:
    https://metka.gg/en/settings/
49. Call of Duty, análise dos arquivos:
    https://github.com/graczu0x0x0x0x0/warzone-config-editor/blob/59e8340c80ead81103e1700a67a60b492f5c3fd1/docs/RAPORT.md
50. Call of Duty, script para o MW4:
    https://github.com/slight-oce/public-opti-files/blob/d5d3eee1594674bdba24f45a284157979f51b3b1/COD%20Config%20Files/MW4/Apply-MW4-Config.ps1
51. THE FINALS, amostra de arquivo (10/04/2026):
    https://github.com/noahlyk/.dotfiles/blob/0700ed5701fcd82df80234d323aa25dafe946cc4/.local/share/Steam/steamapps/compatdata/2073850/pfx/drive_c/users/steamuser/AppData/Local/Discovery/Saved/Config/WindowsClient/GameUserSettings.ini
52. THE FINALS, amostra de arquivo (25/01/2024):
    https://github.com/raculus/PC-Bang-Set/blob/2157f2b2c84146ac8445c3ab1f5e6770c9d9ac5b/cfg/TheFinals/GameUserSettings.ini
53. NetEase, lista de software e hardware proibidos (26/02/2025):
    https://www.marvelrivals.com/guide/20250226/41348_1214569.html
    — proíbe modificar `.ini` ligados à renderização.
54. PUBG, regras de conduta:
    https://pubg.com/en-asia/clause/rules_of_conduct
    — proíbe modificar o cliente, citando `.ini`.
55. PUBG, amostra de `GameUserSettings.ini` (uma das 6 lidas):
    https://github.com/kmanisk/dotfiles/blob/357a6014e217e18c7d53bb9d1472c8aeb0c03886/AppData/Local/TslGame/Saved/Config/WindowsNoEditor/GameUserSettings.ini
56. NVIDIA, jogos com Reflex:
    https://www.nvidia.com/en-us/geforce/technologies/reflex/supported-products/
57. NVIDIA, Reflex no Dota 2 (04/11/2022):
    https://www.nvidia.com/en-us/geforce/news/dota-2-geforce-rtx-nvidia-reflex-support-available-now/

### Termos genéricos

58. Riot, termos de serviço:
    https://www.riotgames.com/en/terms-of-service
59. Epic, termos de serviço (só trecho de busca):
    https://legal.epicgames.com/epicgames/tos
60. Activision, política de segurança e punições:
    https://support.activision.com/articles/call-of-duty-security-and-enforcement-policy
61. Nexon, termos (THE FINALS):
    https://m.nexon.com/terms/825

### Anticheat, executáveis e nomes

62. EA, anúncio do Javelin no Apex:
    https://www.ea.com/games/apex-legends/apex-legends/news/javelin-anticheat-announcement
63. Embark, notas da Season 8:
    https://www.reachthefinals.com/patchnotes/800
64. Embark, "System Integrity Violation" (16/02/2026):
    https://id.embark.games/the-finals/support/faq/78-system-integrity-violation
65. Loja Steam, Deadlock:
    https://store.steampowered.com/app/1422450/
66. SteamDB, atualização do Deadlock de 26/09/2024:
    https://steamdb.com/en/deadlock/patches/09-26-2024-update-33015
67. NetEase, FAQ técnico do Marvel Rivals:
    https://www.marvelrivals.com/guide/20241201/41348_1197223.html
68. Apex, fim do DX11 e executável (05/2025):
    https://note.com/apexconfig/n/n46b58e6cb822?hl=en
69. Ubisoft, relator de bugs R6S-5455 (só resumo de busca):
    https://www.ubisoft.com/en-us/game/rainbow-six/siege/bug-reporter/issues/R6S-5455
70. Manifesto do Ludusavi:
    https://github.com/mtkennerly/ludusavi-manifest/blob/master/data/manifest.yaml
71. TechPowerUp, Vanguard On-Demand:
    https://www.techpowerup.com/350391/vanguard-anti-cheat-adds-on-demand-mode
72. Notebookcheck, Vanguard On-Demand:
    https://www.notebookcheck.net/Riot-Games-Vanguard-no-longer-starts-on-boot-for-supported-PCs.1330138.0.html
73. Wikipédia, volta do nome "Overwatch" (só resumo de busca):
    https://en.wikipedia.org/wiki/Emre_(Overwatch)

### Exemplos publicados do CS2

74. Exemplo de `cs2_video.txt` (szmarczak, 28/09/2023):
    https://gist.github.com/szmarczak/db181b151b87bf3c547e86a094868b33
    — `setting.r_low_latency` `2`, sem explicação dos valores.
75. Exemplo de `cs2_video.txt` (gucu112):
    https://github.com/gucu112/cs2-config/blob/master/cs2_video.txt
    — `setting.r_low_latency` `1`, sem explicação dos valores.

### Significado dos valores

Usadas nas seções de significado dos valores e no motivo de quem não entra. As
que já tinham número acima valem aqui também.

76. SrP-CFG, `media_config.cpp` e `i18n.cpp`:
    https://github.com/RolinShmily/SrP-CFG_ForCS2/blob/163111c4b31e/src/core/media_config.cpp
    e
    https://github.com/RolinShmily/SrP-CFG_ForCS2/blob/163111c4b31e/src/core/i18n.cpp
77. Contagem própria de arquivos publicados no GitHub, achados em busca de
    código (sem link). Para saber se a linha é omitida, a busca foi por
    **outras** chaves do arquivo (CS2, Deadlock, Apex, Fortnite, R6); a conta do
    `bLatencyTweak1` usou arquivos achados por `LatencyTweak2`. São amostras, não
    censo, e arquivo publicado pode ter sido editado à mão.
78. yewds-deadlock-optimizer:
    https://github.com/behexening/yewds-deadlock-optimizer/blob/fbeded11ddd1/optimizationlock_gui.py
79. deadlock-mod-manager:
    https://github.com/deadlock-mod-manager/deadlock-mod-manager/blob/e6dd365de4c0/packages/perf-catalog/curated/video.ts
    — declara que copiou o menu do jogo; não conta.
80. ArdysaModsTools:
    https://github.com/Anneardysa/ArdysaModsTools/blob/9ba4f2cab2e2/Frontend/src/pages/dota2_performance/data.ts
81. pulse-pc:
    https://github.com/Arman715/pulse-pc/blob/eaf8bb5fe4fa/src/Services/GameTuning.cs
82. `video.txt` do Dota 2 publicado:
    https://github.com/ldzanami/SteamAppsSettings/blob/ea87732bc840/570/local/cfg/video.txt
83. `remotecache.vdf` do Dota 2:
    https://github.com/ldzanami/SteamAppsSettings/blob/cfa14633a8a4/570/remotecache.vdf
    e
    https://github.com/dYGamma/MYAU/blob/9fa008268036/CFG_SKINS%20(OSU%2BDOTA)/dotacfg/570/remotecache.vdf
84. Metadados públicos dos apps da Steam, bloco `ufs` (espelho de terceiro):
    https://api.steamcmd.net/v1/info/1172470 (Apex),
    https://api.steamcmd.net/v1/info/359550 (R6 Siege) e
    https://api.steamcmd.net/v1/info/2073850 (THE FINALS).
85. ValorantCM, notas dos testes, na versão citada:
    https://github.com/ItzRxg3/ValorantCM/blob/eccf52338e96/research/settings/notes.md
86. iMA-Switcher, `ui_components.py` e `game_switcher.py`:
    https://github.com/iMAboud/iMA-Switcher/blob/dbd793f3e2af/ui_components.py
    e
    https://github.com/iMAboud/iMA-Switcher/blob/dbd793f3e2af/game_switcher.py
87. gaming-optimizer (VALORANT e Fortnite):
    https://github.com/Pana1245/gaming-optimizer/blob/a88451c0ae80/src/lib/gameSettings.ts
88. unknownutility:
    https://github.com/unknownaimer/unknownutility/blob/5d7646714368/docs/DECISIONS.md
    e
    https://github.com/unknownaimer/unknownutility/blob/cc39402fb52e/config/valorant.json
89. Amostra de `RiotUserSettings.ini`:
    https://github.com/Trn44/Windows-Optimisations-And-Configs/blob/5522d25213e0/Game%20Configs/Valorant/RiotUserSettings.ini
90. Dexerto, Reflex no Apex:
    https://www.dexerto.com/apex-legends/how-to-enable-nvidia-reflex-in-apex-legends-1431209/
91. R5 Flowstate, menu e script, e r5sdk:
    https://github.com/CafeFPS/r5_flowstate/blob/7502fcbd5143/resource/ui/menus/panels/video.res ,
    https://github.com/CafeFPS/r5_flowstate/blob/c409b089929d/vscripts/client/cl_codecallbacks.gnut
    e
    https://github.com/Mauler125/r5sdk/blob/33ed664e3a38/src/engine/sys_dll2.cpp
92. mxtools, a ferramenta (a lista de cvars é a [41]):
    https://github.com/xmx-emm/mxtools/blob/6ddc9072b55a/src/data/apex_game_settings.ts
93. Cópias dos menus do Apex, Seasons 10 e 21:
    https://github.com/fmaule/apex_s10 e
    https://github.com/R5Flowstate/s21-platform
94. Amostras de `settings.cfg`, entre as lidas:
    https://github.com/kerubim-code/APEX-SETTINGS/blob/68c8402b0b18/local/settings.cfg ,
    https://github.com/yssk22/apex-legends-config/blob/c8996a56c48b/local/settings.cfg
    e
    https://github.com/mimikun/dotfiles/blob/ed019ed0337d/game_settings/Apex_Legends/settings.cfg
95. Script de exportação da configuração do Apex:
    https://github.com/Zlsxa/game-config-export/blob/HEAD/apex/Export-ApexConfig.ps1
96. Amostras de `GameSettings.ini`:
    https://github.com/VincentMenzel/siege-config-tracker/blob/c24ae31dabe7/sample/GameSettings.ini
    e
    https://github.com/cheddarfull/Ethan-s-All/blob/0cb1aee519d5/GameSettings.ini
97. Strings lidas do `RainbowSix.exe` (engenharia reversa de terceiro):
    https://github.com/Key1System/Siege-Research/blob/933320fee199/LIVE_RESULTS.md
98. r6-settings-manager, código e `README.md`:
    https://github.com/gerxd/r6-settings-manager/blob/8b9f5eac6fc6/r6_siege_settings_manager.py
    e
    https://github.com/gerxd/r6-settings-manager/blob/8b9f5eac6fc6/README.md
99. siege-backup, ferramenta de cópia das configurações do R6:
    https://github.com/kowyo/siege-backup
100. fortnite-settings-updater:
     https://github.com/DLNOnGithub/fortnite-settings-updater/blob/6ca1e53ba85b/src/FormPage.java
101. Fortnite-Settings-Manager:
     https://github.com/Kronos-VII/Fortnite-Settings-Manager/blob/6e5e06fcb7ae/Settings.cs
102. IcyTweaker:
     https://github.com/P0PP3D/IcyTweaker/blob/3c5c89e5b51e/electron/games/profiles.ts
103. Dump de SDK do Fortnite 23.20:
     https://github.com/FarmEquipment69/Fortnite-23.20-CL-23659353-SDK-Dump
104. FortniteSettingsManager, documentação das chaves:
     https://github.com/N0madical/FortniteSettingsManager/blob/7a62c845e429/dependencies/GameUserSettingsDocumentation.txt
105. Dump de SDK do THE FINALS (terceiro):
     https://github.com/Dear-Tom/Discovery-SDK-Dump/blob/71fefdfbfc21/SDK/StreamlineBlueprint_structs.hpp
     e
     https://github.com/Dear-Tom/Discovery-SDK-Dump/blob/71fefdfbfc21/SDK/EmbarkUserSettings_classes.hpp
106. THE FINALS, arquivo com `Disabled` (12/2023):
     https://pastebin.com/J5uFvn7y
107. THE FINALS, arquivo com `Enabled` (04/2026):
     https://github.com/noahlyk/.dotfiles/blob/e18d77d981e4/.local/share/Steam/steamapps/compatdata/2073850/pfx/drive_c/users/steamuser/AppData/Local/Discovery/Saved/Config/WindowsClient/GameUserSettings.ini
108. THE FINALS, arquivo com `EnabledPlusBoost` (01/2024):
     https://github.com/raculus/PC-Bang-Set/blob/fb1309587977/cfg/TheFinals/GameUserSettings.ini
109. THE FINALS Wiki, opções:
     https://www.thefinals.wiki/wiki/Settings
110. warzone-config-editor, formato do arquivo:
     https://github.com/graczu0x0x0x0x0/warzone-config-editor/blob/74401b6d25e0/docs/FILE_FORMAT.md
111. Hardline, ajustes explicados:
     https://github.com/adrianlunamx/Hardline/blob/70be20d0908c/docs/TWEAKS_EXPLAINED.md
112. Overwatch, arquivo de instruções para agente de IA:
     https://github.com/amazerbeam/The-Pre-Aisle-Plan/blob/868aab72d18d/.claude/skills/pc-gaming-optimizer/SKILL.md

### Páginas que não abriram

Ficaram sem leitura na pesquisa, e o que houvesse nelas pode mudar um veredito:

- **Medições de latência:** TechPowerUp (Reflex no Overwatch), PC Guide,
  Quasarzone, Igor's Lab, PC Games Hardware, fórum e site do Blur Busters (403)
  e bilibili (vazio ou captcha). Vídeos não foram examinados.
- **Jogos:** PCGamingWiki, ajuda e notícias da Epic e fóruns da EA (403); ajuda
  da EA sobre `+fps_max` e melhores configurações (tempo esgotado); suporte do
  PUBG (recusou a leitura).
- **Pistas de CS2:** posts no X (402) e dois guias da comunidade Steam (429).

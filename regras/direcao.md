# Direção do produto

**16/12/2026.** Decisões do dono. Este documento diz para onde o FrameTune vai.
Quem trabalhar no projeto começa por aqui. A régua e os princípios das regras
estão, no detalhe, em [`README.md`](README.md#princípios).

## O produto

1. **Pré-voo.** O FrameTune deixa o ambiente no melhor estado para jogar:
   driver NVIDIA, Windows, energia e processador. É um botão, com o Desfazer
   tudo. A analogia é o console: o ambiente vem pronto, o usuário só senta e
   joga.
2. **O ambiente é do app, o jogo é do jogador.** Tudo o que é do driver e do
   Windows o app decide. Por exemplo, G-SYNC e V-Sync ficam desligados, e quem
   se incomoda com tearing usa um monitor de Hz alto. O app não mexe em
   configuração de jogo: arquivos de configuração, Reflex dentro do jogo,
   gráficos e presets.

## O que entra

3. **Régua.** Um ajuste só entra, ou fica, se cumprir os quatro pontos:

   - **(a) Efeito comprovado** no Windows 11 ou no driver atual. Documentação
     oficial ou análise técnica mostra que a opção é lida e o que ela muda.
     Isso barra mitos, como chaves que o Windows ignora.
   - **(b) Benefício** com pelo menos 2 fontes técnicas sérias e
     independentes: benchmarks com números ou análises técnicas. Fórum, Reddit
     e listas de otimizadores só servem de pista.
   - **(c) Nenhuma piora** medida e conhecida em hardware atual.
   - **(d) Volta com o Desfazer** e respeita o que o anticheat exige.

   Substitui a régua de "2 medições publicadas", de 15/12/2026, e a de
   laboratório.
4. **Equilíbrio.** Nem só input lag, nem só FPS. Se um ajuste melhora um lado e
   piora o outro, só entra com ganho claro e perda de até 3% (FPS médio ou 1%
   low). Entre níveis (Off, On, Ultra), fica o de melhor equilíbrio.
5. **Imagem.** Perda visual quase imperceptível pode entrar, se o ganho passar
   pela régua. Mudança grande de visual, como modelo de DLSS ou qualidade
   gráfica, fica com o jogador.
6. **Padrão do fabricante.** Devolver o padrão não precisa provar benefício. A
   régua vale para tirar do padrão. Exemplos: shader cache ligado, filtragem e
   antialiasing pela aplicação.

   Corrigido em 16/12/2026: a decisão original citava também o indicador de VRR
   desligado. No `NvApiDriverSettings.h`, o padrão do driver para ele é ligado,
   então desligar não devolve o padrão (item 15).

   Atualizado em 16/12/2026: refinada pela decisão 20.

## Como o app trabalha

7. **Sem laboratório e sem medição pelo dono.** O laboratório saiu do
   repositório em 16/12/2026. O histórico do git guarda o código. Sem
   telemetria.
8. **Vigia leve** (planejado para a 0.16.0). O app fica em segundo plano, sem
   janela e sem aviso, olhando a lista de processos, sem tocar no jogo. Liga o
   modo jogo quando qualquer jogo instalado abre e volta ao normal quando ele
   fecha.

   Atualizado em 16/12/2026: o vigia fica adiado, sem versão marcada (decisão
   21).
9. **Sem NVIDIA** (0.15.0). O app aplica o que é do Windows e pula o driver. O
   driver da AMD é eixo futuro.

   Atualizado em 17/12/2026: o driver da AMD sai dos planos (decisão 27).
10. **Checagem de pré-voo da BIOS** (0.17.0). Detecta poucas coisas com ganho
    comprovado pela régua. XMP/EXPO é o principal candidato. Mostra uma linha
    de guia só quando acha o problema.

    Atualizado em 16/12/2026: passa para a 0.16.0 (decisão 21). Os candidatos
    estão em [`candidatos-ambiente.md`](candidatos-ambiente.md).

    Atualizado em 16/12/2026: na 0.16.0 entrou só o XMP/EXPO
    ([detalhe](candidatos-ambiente.md#xmpexpo)). O resto ficou fora pela régua:

    - Resizable BAR nas Intel Arc: só a própria Intel recomenda, e não há método
      de detecção validado.
    - Um pente só e CPPC em X3D de dois CCDs: sem as 2 fontes.
    - SMT: resultado misto, sem linha de guia.
11. **AtlasOS.** O app cobre PCs com e sem Atlas. Os ajustes do Windows que
    importam para jogo entram pela régua mesmo que o Atlas também os faça. No
    PC com Atlas o app não grava nada, porque já está certo. Remoção de
    bloatware fica fora. Substitui "Nada que o AtlasOS já aplique".

    Atualizado em 16/12/2026: refinada pelas decisões 20 e 22.
12. **Dicas da janela.** Uma dica curta e informativa por jogo com Reflex: o On
    reduz a latência; em alguns jogos o 1% low cai um pouco; o Boost não
    mostrou ganho. Nenhuma outra.
13. **Anticheat.** Quando um anticheat conhecido exige um estado, o app segue.
    Por isso ele nunca desliga a VBS nem a HVCI (Riot Vanguard e FACEIT) e não
    mexe no CFG (Riot Vanguard). Fora disso, a régua decide, como nas
    mitigações de CPU. A tabela de exigências está em
    [`README.md`](README.md#anticheat).
14. **Padrão de ajuste novo**, como o do HAGS. Ligado por padrão, sem
    interruptor nem aviso. O [README da raiz](../README.md) explica o que muda
    e se precisa reiniciar, e o Desfazer tudo volta.

## Versão 0.14.0

15. **Regras atuais pela régua nova.**
    - Ficam: baixa latência Ultra, HAGS (o DLSS Frame Generation exige HAGS),
      G-SYNC e V-Sync desligados, shader cache e filtragem e antialiasing pela
      aplicação.
    - Saem: os dois presets de DLSS forçados; a GPU em desempenho máximo por
      jogo, porque nenhum ganho medido se sustentou; e a filtragem de textura
      em alto desempenho, sem ganho na medição atual e com custo de imagem.
    - Os indicadores de MFAA e triple buffering deixam de ser forçados.

    Corrigido em 16/12/2026: a decisão original mantinha o indicador de VRR
    desligado, na ideia de que isso devolvia o padrão da NVIDIA. No
    `NvApiDriverSettings.h` o padrão é ligado. Sem ganho de desempenho, a regra
    não passa na régua; e, com o G-SYNC desligado (regra `sync-desligado`), o
    indicador nem aparece. Ele deixa de ser forçado.

    A pesquisa está em `local/pesquisa/regua-nova-regras.md` (fora do git).
16. **Abandonado: gravar no arquivo de configuração dos jogos**, como o Reflex
    On no CS2 e em outros. Contraria o item 2. O registro da pesquisa fica em
    [`candidatos-jogo.md`](candidatos-jogo.md).

## Ordem das versões

17. A ordem é esta:

    | Versão | O que traz |
    |---|---|
    | 0.14.0 | Limpeza e driver |
    | 0.15.0 | Windows pela régua nova (retriagem dos 86 ajustes já pesquisados e pesquisa nova) e app sem NVIDIA |
    | 0.16.0 | Vigia e modo jogo |
    | 0.17.0 | Checagem de pré-voo |

    Atualizado em 16/12/2026 (decisão 21): o vigia sai da ordem, e a checagem
    de pré-voo passa a ser a 0.16.0:

    | Versão | O que traz |
    |---|---|
    | 0.15.0 | Windows pela régua nova e app sem NVIDIA |
    | 0.16.0 | Checagem de pré-voo da BIOS (feita) |

    A próxima versão ainda não está definida.

    Atualizado em 16/12/2026 (decisão 23): a 0.17.0 é o driver profundo.

    | Versão | O que traz |
    |---|---|
    | 0.15.0 | Windows pela régua nova e app sem NVIDIA (feita) |
    | 0.16.0 | Checagem de pré-voo da BIOS (feita) |
    | 0.17.0 | Driver NVIDIA profundo pela régua nova |

    Atualizado em 17/12/2026 (decisões 28 e 30): a 0.17.0 está feita. A 0.17.1
    e a 0.17.2 tiram a assinatura das atualizações. Depois, manutenção.

    | Versão | O que traz |
    |---|---|
    | 0.17.0 | Driver NVIDIA profundo pela régua nova (feita) |
    | 0.17.1 | O app deixa de exigir a assinatura das atualizações |
    | 0.17.2 | O lançamento deixa de assinar |

## Versão 0.15.0

A retriagem está em
[`varredura-windows.md`](varredura-windows.md#retriagem-pela-régua-nova-16122026)
e os ajustes fora do catálogo em
[`candidatos-ambiente.md`](candidatos-ambiente.md). O Windows 11 atual já vem bem
ajustado: dos 86 ajustes, só as otimizações para jogos em janela entram.

Sobre a numeração: 18 e 19 foram decisões sobre G-SYNC e regras de padrão do
fabricante. Elas não têm item próprio: estão registradas nas decisões 2, 6 e 15.

20. **Devolver o padrão só onde o valor mudado faz mal** (16/12/2026): piora
    medida ou risco documentado. Refina as decisões 6 e 11.
    - **Devolve:** Modo de Jogo desligado; arquivo de paginação desligado; TRIM
      desligado; CPU idle desligado; estacionamento de núcleos desligado, e
      plano fora do Equilibrado em X3D de dois CCDs; opções de depuração (HPET
      forçado, dynamic tick, preempção da GPU, `ThreadDpc`, TDR desligado);
      `ForegroundLockTimeout` zerado; filas de mouse e teclado reduzidas;
      economia de energia sempre ligada (**pendente**, ver abaixo).
    - **Pendente** (16/12/2026): a economia de energia sempre ligada não foi
      implementada. A documentação da Microsoft diz que o usuário pode deixá-la
      sempre ligada nas Configurações, mas não diz onde isso é gravado nem como
      ler ou desfazer. O limiar `ESBATTTHRESHOLD` é documentado como
      porcentagem de bateria, sem dizer que 100 liga sempre na tomada; e a
      política `EnableEnergySaver` é de administrador, não é o botão do usuário.
    - **Neutros, o app não mexe**, para não brigar com o AtlasOS à toa:
      `NetworkThrottlingIndex`, `Win32PrioritySeparation`, power throttling, FSO
      global, IPv6, autotuning de TCP e limite de raw input.
    - **Fica fora:** MPO (a NVIDIA publica a correção que o desliga para quem tem
      cintilação) e gravação em segundo plano (função do usuário).
21. **O vigia fica adiado** (16/12/2026) até aparecer um ajuste que passe na
    régua e precise dele. A pesquisa derrubou os três que o pediriam: o plano
    Alto desempenho, o timer resolution e o modo Melhor desempenho. A ordem
    passa a ser 0.15.0 Windows e app sem NVIDIA, 0.16.0 checagem de pré-voo da
    BIOS.

    Atualizado em 17/12/2026: o vigia não é gatilho da manutenção (decisão 28).
22. **X3D de dois CCDs volta ao Equilibrado a partir de qualquer plano**
    (16/12/2026), inclusive o do AtlasOS e os de fabricante. É uma aplicação da
    decisão 20: a AMD recomenda o Equilibrado, e o risco é documentado, porque o
    jogo pode cair no CCD sem o cache extra. No 7950X3D, o CCD com cache foi
    cerca de 21% mais rápido
    ([ComputerBase](https://www.computerbase.de/artikel/prozessoren/amd-ryzen-9-7950x3d-test.83096/seite-2)),
    medido com o CCD forçado pela BIOS. Nenhuma fonte mede o que outro plano
    custa. O Desfazer tudo volta o plano anterior.

Um mito que a pesquisa barrou: o Windows atual ignora `SecondLevelDataCache` e
`ThirdLevelDataCache`
([detalhe](candidatos-ambiente.md#l2-e-l3-pelo-registro-mito)).

## Versão 0.17.0

A retriagem está em
[`varredura-inspector.md`](varredura-inspector.md#retriagem-pela-régua-nova-16122026).
O resultado em uma frase: nenhuma setting nova passa; o valor está em corrigir o
que guias e otimizadores estragam.

23. **O eixo é o driver NVIDIA "profundo" pela régua nova** (16/12/2026). A
    pesquisa cobre o que guias e otimizadores costumam mexer, mais os
    candidatos já pesquisados. Não cobre o catálogo inteiro de 744 settings.
24. **Alcance das correções do driver** (16/12/2026). Valem no perfil global e
    nos perfis dos jogos instalados. Só no valor que alguém gravou, nunca no de
    fábrica da NVIDIA. Devolvem o valor de fábrica, e o Desfazer volta o que
    estava. É a decisão 20 aplicada ao driver. Cada correção diz em quais
    perfis vale.
25. **Resultado da rodada** (16/12/2026). Nenhuma setting nova entra. Entram
    estas [correções](varredura-inspector.md#correções-aprovadas-pelo-dono):

    - rBAR diferente do de fábrica. No driver 621.40, a NVIDIA o liga em 58
      perfis e o desliga de propósito em 16;
    - shader cache desligado num perfil de jogo;
    - shader cache minúsculo;
    - antialiasing forçado num perfil de jogo;
    - supersampling de transparência forçado;
    - FXAA forçado no perfil global;
    - SILK Smoothness em High ou Ultra;
    - P-State 0 forçado;
    - GPU integrada forçada em notebook, só nos perfis de jogo. No global,
      forçar a integrada pode ser escolha de bateria.

    O PhysX de 32 bits desligado nas RTX 50 fica **fora: ID sem documentação
    oficial**. Ele e a GPU integrada dependiam do cabeçalho da NVAPI. No R620,
    os IDs do Optimus estão. O do PhysX (`0x5067ECC4`) não está, só no XML do
    Profile Inspector
    ([detalhe](varredura-inspector.md#correções-aprovadas-pelo-dono)).

    **rBAR nos dois sentidos** (escolha do dono, 16/12/2026). A correção também
    religa o rBAR que alguém desligou onde a NVIDIA o liga. A NVIDIA só o liga
    onde validou o ganho
    ([detalhe](varredura-inspector.md#correções-aprovadas-pelo-dono)).

    E mais duas escolhas:

    - "Prefer maximum performance" no perfil global é **neutro**: o app não
      corrige.
    - O Smooth Motion é escolha de imagem e fica com o jogador, como o modelo
      de DLSS (decisão 5).

## Ferramenta do driver

26. **O app continua falando direto com a NVAPI da NVIDIA** (16/12/2026), na
    parte de perfis do driver (DRS), pelo crate `nvt-drs`. É o mesmo motor que o
    NVIDIA Profile Inspector usa por baixo. O app já lê e grava qualquer
    setting, inclusive as ocultas e as de 64 bits, então tem o mesmo alcance do
    Inspector.

    - A lista de nomes de settings ocultas que a comunidade mantém no Profile
      Inspector (`CustomSettingNames.xml` / `Reference.xml`) serve só como fonte
      para a pesquisa. O app não depende dela.
    - O limite no driver não é o acesso, é a evidência: a régua (item 3).
    - Outros SDKs da NVIDIA ficam fora. Reflex e Streamline são integrados pelo
      jogo. O NVML (limite de energia, clocks, overclock e undervolt) seria
      outro tipo de ajuste, com risco de instabilidade e régua própria, e fica
      fora por enquanto.

## Manutenção

27. **Para quem é** (17/12/2026). O FrameTune é para o dono e poucos
    conhecidos. Não há trabalho de distribuição, e o driver da AMD sai dos
    planos. Atualiza a decisão 9.
28. **Manutenção** (17/12/2026). O projeto entra em manutenção na 0.17.2. Só
    volta a ter trabalho por um destes gatilhos:

    | Gatilho | O que se faz |
    |---|---|
    | Depois de atualizar o driver ou o Windows, o app mostra erro ou um ajuste que não se resolve ao aplicar | Corrigir e lançar 0.17.x |
    | Um ajuste faz mal: piora num jogo, conflito com anticheat ou falha de segurança | Corrigir ou retirar, com prioridade |
    | Alguém passa a usar hardware em que uma correção nunca foi conferida: placa com rBAR, notebook com duas GPUs, X3D de dois CCDs | Conferir nesse PC e só mexer no código se falhar |
    | Aparece um ajuste novo já com as 2 fontes que a régua exige | Avaliar pela régua, sem rodada periódica de pesquisa |

    Não são gatilhos: o vigia (decisão 21), o driver da AMD, recurso novo por
    vontade de construir e atualização de dependência sem falha de segurança.

    Motivo: as varreduras do Windows, do ambiente e do driver renderam um único
    ajuste novo, as otimizações para jogos em janela.
29. **Como se descobre que algo parou** (17/12/2026). Por hábito. Quem usa abre
    o app depois de atualizar o driver NVIDIA ou de uma atualização grande do
    Windows. A janela mostra o erro e também busca versão nova. A falha da
    tarefa do logon só fica no `aplicar.log`. Um aviso na tela foi considerado
    e ficou fora, porque o dano de uma falha é baixo.

    Atualizado em 17/12/2026: depois de um driver novo, a reaplicação passa a
    ser automática (decisão 33). Abrir o app continua sendo o jeito de ver erros
    e de buscar versão nova.
30. **Atualização sem assinatura** (17/12/2026). A atualização continua
    automática, por HTTPS, com tamanho e SHA-256 conferidos, mas deixa de exigir
    a assinatura Minisign.

    - **Motivo:** a chave secreta só existe no secret do GitHub, sem cópia que o
      dono possa recuperar, e ele preferiu não depender dela.
    - **Em duas versões:** a 0.17.1 ainda sai assinada, porque a 0.17.0 e as
      anteriores exigem, e o app dela já não pede assinatura. A 0.17.2 tira a
      assinatura do lançamento. Cada PC precisa passar pela 0.17.1; quem pular
      instala a seguinte à mão.
    - **Risco aceito:** o SHA-256 vem do mesmo lugar que o MSI, então detecta
      download corrompido, não troca maliciosa. A proteção passa a ser a conta
      do GitHub, com verificação em duas etapas.

    Atualizado em 17/12/2026: a 0.17.2 só é publicada depois que todos os PCs
    estiverem na 0.17.1. O secret `NV_TUNER_MINISIGN_KEY` é apagado depois que
    um PC passar sozinho da 0.17.1 para a 0.17.2.
31. **Publicação deste PC, sem CI** (17/12/2026). A 0.17.2 tira o CI e o
    workflow de release do GitHub. A versão passa a ser publicada do PC do dono
    com um comando, `instalador\publicar.ps1`
    ([como lançar](../CONTRIBUTING.md#como-lançar-uma-versão)).

    - **Motivo:** o processo antigo levava cerca de 17 a 20 minutos por versão,
      quase tudo compilação do zero e conferência repetida, e o projeto está em
      manutenção para poucas pessoas.
    - **O que fica:** os testes, porque o app grava no driver e no Windows como
      administrador. O comando os roda antes de publicar.
    - **Custo aceito:** lançar uma versão depende do PC do dono, com Rust,
      .NET SDK e `gh`.
32. **TCP Optimizer fica fora** (17/12/2026). Nada dele entra no FrameTune: ele
    ajusta TCP, e os jogos competitivos conferidos usam UDP
    ([detalhe](candidatos-ambiente.md#tcp-optimizer-17122026)).
33. **Reaplicar depois de um driver novo** (17/12/2026). A tarefa agendada, que
    aplicava os ajustes só no logon, passa a rodar também cerca de 3 minutos
    depois da instalação de um driver NVIDIA. O Windows registra essa
    instalação, e é esse registro que dispara a tarefa. Ela passa a rodar também
    em notebook na bateria. O `--plano`, modo de diagnóstico que só lê, passa a
    listar quais ajustes do driver estão pendentes.

    - **Travas:** com jogo aberto, com o app desligado pelo Desfazer tudo ou com
      a janela do FrameTune aberta, ela não grava nada. Com jogo aberto ou com a
      janela do FrameTune aberta, os ajustes ficam para o próximo logon ou para
      a próxima abertura do app; depois do Desfazer tudo, só voltam quando o app
      for religado.
    - **Motivo:** instalar um driver pode apagar ajustes do perfil, e até aqui
      eles só voltavam no logon ou ao abrir o app.
    - **Observado:** numa atualização observada em 17/12/2026, da 621.40 para a
      621.47, 10 dos 11 ajustes globais continuaram. Sumiu só o do shader cache,
      cujo padrão de fábrica já é ligado, então não houve perda prática. Numa
      instalação limpa a perda deve ser maior, mas isso não foi testado.
    - **Não é o vigia** da decisão 21: nada fica em segundo plano.
    - **MCP do NVIDIA App:** o servidor foi avaliado, e o app não depende dele,
      porque só funcionaria com o NVIDIA App instalado e respondendo.

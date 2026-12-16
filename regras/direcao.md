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

## Como o app trabalha

7. **Sem laboratório e sem medição pelo dono.** O laboratório saiu do
   repositório em 16/12/2026. O histórico do git guarda o código. Sem
   telemetria.
8. **Vigia leve** (planejado para a 0.16.0). O app fica em segundo plano, sem
   janela e sem aviso, olhando a lista de processos, sem tocar no jogo. Liga o
   modo jogo quando qualquer jogo instalado abre e volta ao normal quando ele
   fecha.
9. **Sem NVIDIA** (0.15.0). O app aplica o que é do Windows e pula o driver. O
   driver da AMD é eixo futuro.
10. **Checagem de pré-voo da BIOS** (0.17.0). Detecta poucas coisas com ganho
    comprovado pela régua. XMP/EXPO é o principal candidato. Mostra uma linha
    de guia só quando acha o problema.
11. **AtlasOS.** O app cobre PCs com e sem Atlas. Os ajustes do Windows que
    importam para jogo entram pela régua mesmo que o Atlas também os faça. No
    PC com Atlas o app não grava nada, porque já está certo. Remoção de
    bloatware fica fora. Substitui "Nada que o AtlasOS já aplique".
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

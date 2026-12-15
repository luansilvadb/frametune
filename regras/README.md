# Regras

Regras declarativas que o nv-tuner usa para decidir como configurar o perfil
do driver NVIDIA (global e por jogo). Lidas e validadas pelo módulo `nucleo`
do crate `nv-tuner` e embutidas no binário.

| Arquivo | Conteúdo |
|---|---|
| `settings.toml` | Catálogo de settings: nome simbólico → ID DRS e valores aceitos, e os ajustes do Windows (`[[sistema]]`) numa lista permitida de lugares do registro (também é a lista permitida de gravação) |
| `base.toml` | Regras: baseline global, V-Sync e G-SYNC sempre desligados, HAGS ligado no Windows e override de DLSS |
| `jogos.toml` | Base de jogos competitivos: executáveis, anticheat e o que ajustar dentro de cada jogo |
| `candidatos-atlas.md` | Itens do guia do AtlasOS medidos, com o protocolo da captura manual em jogo |
| `candidatos-drs.md` | Settings DRS fora do guia do Atlas, rejulgamento das regras, os simuladores e o critério (estabilidade > latência > FPS) |
| `candidatos-sistema.md` | Ajustes do Windows medidos no simulador e os que ficaram de fora |
| `varredura-inspector.md` | Registro da varredura do driver: cada setting da NVAPI e do NVIDIA Profile Inspector, ocultas inclusive, com o desfecho |
| `varredura-windows.md` | Registro da busca aberta por ajustes do Windows: cada ajuste considerado, com o desfecho |

## Princípios

- Regras são dados, não código: revisáveis em PR e testáveis isoladamente.
- A preferência do usuário (limite de FPS) manda na setting que governa.
- Não há teto de qualidade: `impacto_visual` é informativo e toda regra
  estável entra, qualquer que seja o impacto, leve ou forte. A exceção são
  os ajustes que reduzem a segurança do PC (VBS, HVCI e mitigações de CPU),
  que seguem o último item desta lista.
- Regra que gasta mais energia ou esquenta mais vale só com o jogo aberto,
  no perfil do jogo. Energia ou clock fora do jogo (perfil global ou ajuste
  do Windows sempre ativo) vai para decisão humana.
- Toda regra tem motivo e evidência, sem dados pessoais.
- Só regras `estavel` entram no app, por um de dois caminhos
  ([critério](candidatos-drs.md#fonte-oficial-e-sem-piora)):
  1. **Fonte oficial mais sem piora.** Microsoft, NVIDIA ou o fabricante do
     hardware diz que o ajuste ajuda em jogo (desempenho, frametime ou
     latência), e a medição no simulador dá `sem piora: sim`, sem rodada de
     confirmação. A regra é escrita à mão em `regras/`, com a fonte e a
     medição na `evidencia`: o `decidir --aplicar` não grava este caminho.
  2. **Ganho medido e confirmado**, o caminho de sempre. É o único que o
     `decidir --aplicar` grava.

  Não contam como fonte oficial: documentação que só descreve o ajuste;
  comunidade (fóruns, Blur Busters, AtlasOS, NVIDIA Profile Inspector,
  imprensa); fonte retirada pelo próprio autor. "Não alcançado" pelo
  simulador não é "sem piora". A régua vale para trás: a retriagem de
  15/12/2026 não achou candidato novo
  ([resultado](candidatos-drs.md#retriagem-pela-régua-de-15122026)).
  Exceção: `hags-ligado` entrou por decisão do dono, com uma rodada só e sem
  a confirmação que o critério pede
  ([resultado](candidatos-sistema.md#resultado-do-hags-1-12122026)).
- Regra só sai com piora medida: tirá-la melhora a medição, com
  confirmação, e nenhuma API piora. Sem ganho no simulador ela fica, e o `motivo` anota
  "sem evidência de ganho". Higiene (shader cache, indicadores, filtragem
  pela aplicação) e DLSS ficam por política.
- Ajustes do Windows seguem o contrato do driver: original guardado antes,
  Desfazer tudo volta. HKLM a tarefa do logon grava; HKCU só a janela, na
  sessão do usuário. Nada que o AtlasOS já aplique.
- Ajuste que exige reiniciar o PC só entra medido com reinício, pela mesma
  régua ([Com reinício](candidatos-drs.md#com-reinício)). A trava de anticheat
  do laboratório bloqueia só a proteção que uma fonte oficial diz ser
  exigida por um anticheat instalado (hoje: Riot Vanguard, VBS e HVCI;
  FACEIT, VBS). Nos demais, a fonte não diz, a entrada não tem fonte ou o
  anticheat está fora da tabela: a medição só avisa. Se a varredura falhar,
  todo candidato que desliga proteção fica bloqueado. O app só grava o
  registro; quem reinicia o PC é o usuário.
- Ajuste que reduz a segurança do PC (VBS, HVCI, mitigações de CPU) nunca
  entra automático. Se algum passar na régua, entra só como opção na janela,
  desligada por padrão, com o texto do que se perde. Um interruptor serve a
  VBS e a HVCI; as mitigações de CPU, se passarem, têm interruptor próprio.
  Com a opção ligada: se a proteção for religada fora do app, ele não a
  regrava, desliga o interruptor e avisa na janela; se um jogo que exige a
  proteção for instalado, a tarefa do logon devolve a proteção ao original
  (vale no próximo reinício) e a janela diz qual jogo pediu. O app ainda não
  tem essa opção: ela só será feita se algum candidato passar.

## Medição

- **Simuladores.** O `nvt-sim` decide o DirectX 11 e o `nvt-bevy` (Bevy,
  cidade procedural) decide DirectX 12 e Vulkan. Os dois marcam quando leem a
  entrada, e o PresentMon diz quando o quadro chega à tela (entrada→tela).
  Detalhes em [`candidatos-drs.md`](candidatos-drs.md#simulador-bevy).
- **Base.** As regras deste diretório (`settings.toml` e `base.toml` da
  árvore), aplicadas pelo próprio `nvt-medir` com o motor do app e desfeitas
  no fim. O FrameTune instalado fica desligado (Desfazer tudo) e fechado; o
  medidor confere antes de cada sessão e recusa medir com ele ligado.
- **Trava.** A sessão só vale sem V-Sync e com tearing (`SyncInterval 0` e
  `AllowsTearing 1` em 98 % das linhas ou mais), com o simulador em primeiro
  plano e o Hz constante. Sessão recusada sai da conta.
- **Protocolo.** Sessões de 12 s medidos, 4 de base e 4 do candidato por
  API, e a melhora confirmada em 4 + 4 sessões novas; critério em
  [`candidatos-drs.md`](candidatos-drs.md#critério). Tendência de 1 a 2 %,
  com todas as sessões do mesmo lado e sem piora de estabilidade ou latência,
  ganha a **rodada limítrofe**: 8 + 8 sessões, promove com ganho de 1 % ou
  mais e p ≤ 1/70, confirmado em outras 8 + 8 com p ≤ 1/20.
- **Com reinício.** VBS, HVCI, mitigações de CPU e HAGS só valem depois de
  reiniciar e são medidos pelo `nvt-medir reinicio`, que conta boots no lugar
  de sessões, sem rodada limítrofe. Ele só reinicia o PC com `--sozinho` e
  não propõe regra. O relatório da campanha diz, de cada candidato,
  `sem piora: sim`, `não (…)` ou `indeterminado (…)` e grava o veredito no
  `campanha.json`. A regra `hags-ligado` não entra na base do `auto`: o
  efeito dela só viria no boot seguinte.
- **Protocolo antigo.** As 3 sessões de 60 s de
  [`candidatos-atlas.md`](candidatos-atlas.md) valem para a captura manual em
  jogo e explicam as execuções automáticas até 02/12. A "Medição automática"
  daquele arquivo descreve o fluxo anterior (app instalado ligado como base,
  `auto` gravando em `regras/`); onde ele diverge deste, vale este.
- **Decisão.** O `auto` só mede e propõe. Só o `nvt-medir decidir … --aplicar`
  grava em `regras/`, com `regras/` limpo no git; ajuste do Windows que exige
  chave nova na lista permitida sai dele como proposta e entra à mão. O
  `decidir` também imprime, de cada candidato, `sem piora: sim`, `não (…)` ou
  `indeterminado (…)` e guarda o veredito no `decisoes-conjuntas.json`, sem
  mudar a decisão nem o que o `--aplicar` grava. A regra do caminho de fonte
  oficial mais sem piora entra à mão.
- **Registros.** Cada setting do driver considerada fica em
  [`varredura-inspector.md`](varredura-inspector.md) e cada ajuste do Windows
  em [`varredura-windows.md`](varredura-windows.md), com o desfecho.

Comandos em [`CONTRIBUTING.md`](../CONTRIBUTING.md#medir).

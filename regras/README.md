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
  estável entra, qualquer que seja o impacto, leve ou forte.
- Regra que gasta mais energia ou esquenta mais vale só com o jogo aberto,
  no perfil do jogo. Energia ou clock fora do jogo (perfil global ou ajuste
  do Windows sempre ativo) vai para decisão humana.
- Toda regra tem motivo e evidência, sem dados pessoais.
- Só regras `estavel`, com evidência medida, entram no app. Exceção:
  `hags-ligado` entrou por decisão do dono, com uma rodada só e sem a
  confirmação que o critério pede
  ([resultado](candidatos-sistema.md#resultado-do-hags-1-12122026)).
- Regra só sai com piora medida: tirá-la melhora a medição, com
  confirmação, e nenhuma API piora. Sem ganho no simulador ela fica, e o `motivo` anota
  "sem evidência de ganho". Higiene (shader cache, indicadores, filtragem
  pela aplicação) e DLSS ficam por política.
- Ajustes do Windows seguem o contrato do driver: original guardado antes,
  Desfazer tudo volta. HKLM a tarefa do logon grava; HKCU só a janela, na
  sessão do usuário. Nada que o AtlasOS já aplique.
- Ajuste que exige reiniciar o PC só entra medido com reinício, pela mesma
  régua ([Com reinício](candidatos-drs.md#com-reinício)). Proteção exigida por
  um jogo instalado, ou sem fonte oficial que confirme que ele não a exige,
  fica ligada. O app só grava o registro; quem reinicia o PC é o usuário.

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
  não propõe regra. A regra `hags-ligado` não entra na base do `auto`: o
  efeito dela só viria no boot seguinte.
- **Protocolo antigo.** As 3 sessões de 60 s de
  [`candidatos-atlas.md`](candidatos-atlas.md) valem para a captura manual em
  jogo e explicam as execuções automáticas até 02/12. A "Medição automática"
  daquele arquivo descreve o fluxo anterior (app instalado ligado como base,
  `auto` gravando em `regras/`); onde ele diverge deste, vale este.
- **Decisão.** O `auto` só mede e propõe. Só o `nvt-medir decidir … --aplicar`
  grava em `regras/`, com `regras/` limpo no git; ajuste do Windows que exige
  chave nova na lista permitida sai dele como proposta e entra à mão.
- **Registros.** Cada setting do driver considerada fica em
  [`varredura-inspector.md`](varredura-inspector.md) e cada ajuste do Windows
  em [`varredura-windows.md`](varredura-windows.md), com o desfecho.

Comandos em [`CONTRIBUTING.md`](../CONTRIBUTING.md#medir).

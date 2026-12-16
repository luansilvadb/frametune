# Regras

Regras declarativas que o nv-tuner usa para decidir como configurar o perfil
do driver NVIDIA (global e por jogo) e o Windows. Lidas e validadas pelo módulo
`nucleo` do crate `nv-tuner` e embutidas no binário.

| Arquivo | Conteúdo |
|---|---|
| `direcao.md` | Direção do produto: as decisões do dono. Comece por aqui |
| `settings.toml` | Catálogo de settings: nome simbólico → ID DRS e valores aceitos, e os ajustes do Windows (`[[sistema]]`) numa lista permitida de lugares do registro (também é a lista permitida de gravação) |
| `base.toml` | Regras: baseline global, V-Sync e G-SYNC desligados e HAGS ligado no Windows |
| `jogos.toml` | Base de jogos competitivos: executáveis, anticheat e a dica dentro do jogo |
| `candidatos-jogo.md` | Registro histórico: pesquisa das dicas e da gravação em arquivos de jogo, que foi abandonada |
| `candidatos-atlas.md` | Registro histórico: itens do guia do AtlasOS medidos no laboratório |
| `candidatos-drs.md` | Registro histórico: settings DRS fora do guia do Atlas, rejulgamento das regras, simuladores e critério |
| `candidatos-sistema.md` | Registro histórico: ajustes do Windows medidos no simulador e os que ficaram de fora |
| `varredura-inspector.md` | Registro histórico: cada setting da NVAPI e do NVIDIA Profile Inspector, ocultas inclusive, com o desfecho |
| `varredura-windows.md` | Registro histórico: cada ajuste do Windows considerado, com o desfecho |
| `candidatos-ambiente.md` | Pesquisa de 16/12/2026: ajustes de ambiente fora do catálogo e a checagem de pré-voo da BIOS |

## Princípios

A direção do produto está em [`direcao.md`](direcao.md).

- Regras são dados, não código: revisáveis em PR e testáveis isoladamente.
- Toda regra tem motivo e evidência, sem dados pessoais. A `evidencia` traz as
  fontes, com links e números.
- Só regras `estavel` entram no app. A regra é escrita à mão em `regras/`.
- A preferência do usuário (limite de FPS) manda na setting que governa.
- Regra que gasta mais energia ou esquenta mais vale só com o jogo aberto,
  no perfil do jogo. Energia ou clock fora do jogo (perfil global ou ajuste
  do Windows sempre ativo) vai para decisão humana.
- Ajustes do Windows seguem o contrato do driver: original guardado antes,
  Desfazer tudo volta. HKLM a tarefa do logon grava; HKCU só a janela, na
  sessão do usuário.
- O projeto não mede em laboratório nem coleta telemetria
  ([Medição](#medição)).

### Ambiente e jogo

- **O ambiente é do app.** O que é do driver e do Windows o app decide. G-SYNC
  e V-Sync ficam desligados: quem se incomoda com tearing usa um monitor de Hz
  alto.
- **O jogo é do jogador.** O app não mexe em arquivos de configuração, no
  Reflex dentro do jogo, em gráficos nem em presets.

### Régua

Um ajuste só entra, ou fica, se cumprir os quatro pontos:

- **(a) Efeito comprovado** no Windows 11 ou no driver atual. Documentação
  oficial ou análise técnica mostra que a opção é lida e o que ela muda. Isso
  barra mitos, como chaves que o Windows ignora.
- **(b) Benefício** com pelo menos 2 fontes técnicas sérias e independentes:
  benchmarks com números ou análises técnicas. Fórum, Reddit e listas de
  otimizadores só servem de pista.
- **(c) Nenhuma piora** medida e conhecida em hardware atual.
- **(d) Volta com o Desfazer** e respeita o que o [anticheat](#anticheat)
  exige.

Esta régua substituiu, em 16/12/2026, a de "2 medições publicadas" e a de
laboratório.

### Equilíbrio

Nem só input lag, nem só FPS. Se um ajuste melhora um lado e piora o outro, só
entra com ganho claro e perda de até 3% (FPS médio ou 1% low). Entre níveis
(Off, On, Ultra), fica o de melhor equilíbrio.

### Imagem

Perda visual quase imperceptível pode entrar, se o ganho passar pela régua.
Mudança grande de visual, como modelo de DLSS ou qualidade gráfica, fica com o
jogador. O campo `impacto_visual` é informativo: o app aplica toda regra
estável.

### Padrão do fabricante

Devolver o padrão não precisa provar benefício: shader cache ligado, filtragem
e antialiasing pela aplicação, por exemplo. A régua vale para tirar do padrão.

Corrigido em 16/12/2026: o indicador de VRR desligado saiu desta lista e das
regras. O padrão do driver é ligado, então desligar não devolve o padrão. Sem
ganho de desempenho, não passa na régua; e, com o G-SYNC desligado (regra
`sync-desligado`), o indicador nem aparece.

Refinado em 16/12/2026 ([decisão 20](direcao.md#versão-0150)): o app devolve o
padrão só onde o valor mudado faz mal, por piora medida ou risco documentado, como
o Modo de Jogo desligado. Nos neutros, como o `Win32PrioritySeparation`, não
mexe, para não brigar com o AtlasOS à toa.

### AtlasOS

O AtlasOS não é limite. O app cobre PCs com e sem Atlas. Um ajuste do Windows
que importa para jogo entra pela régua, mesmo que o Atlas também o faça: no PC
com Atlas, o que já está certo fica como está. Onde o valor mudado faz mal, o
app devolve o padrão, mesmo que a mudança seja do Atlas; nos valores neutros,
não mexe ([decisão 20](direcao.md#versão-0150)). Assim, num Ryzen X3D de dois
CCDs, ele volta ao plano Equilibrado a partir de qualquer plano, inclusive o do
Atlas ([decisão 22](direcao.md#versão-0150)). Remoção de bloatware fica fora.

### Anticheat

Quando um anticheat conhecido exige um estado (ligado ou desligado), o app
segue o anticheat. Vale para todos os anticheats conhecidos, instalados ou não.
Nos demais casos, a régua decide.

Por isso **o app nunca desliga a VBS nem a HVCI** e não mexe no Control Flow
Guard (CFG). As mitigações de CPU, que nenhum anticheat da tabela exige, passam
pela régua como qualquer ajuste.

Fontes oficiais lidas em 12/12/2026; a do CFG, em 15/12/2026. Só há exigência
quando a fonte diz que o anticheat exige.

| Anticheat | O que exige | Fonte |
|---|---|---|
| Riot Vanguard | VBS, HVCI e CFG | [requisitos de segurança](https://support.riotgames.com/en-us/riot/performance/vanguard-security-requirements) e, do CFG, [erro VAN9002](https://support.riotgames.com/en-us/riot/client/error-van-9002) |
| FACEIT | VBS | [suporte FACEIT](https://support.faceit.com/hc/en-us/articles/23117181142556) |
| Easy Anti-Cheat | Nada registrado: os requisitos extras são ligados por jogo, e a fonte não diz quais | [requisitos extras](https://easy.ac/support/articles/additional-security-requirements) |
| EA Javelin | Nada registrado: a fonte pede VBS e HVCI disponíveis (“capable”), sem dizer que precisam estar ligadas | [Battlefield 6](https://www.ea.com/games/battlefield/battlefield-6/news/get-ready-for-battlefield-6) |
| Ricochet | Nada sobre VBS, HVCI ou mitigações de CPU | [TPM e Secure Boot](https://support.activision.com/articles/trusted-platform-module-and-secure-boot) |
| NetEase Game Security | Nada sobre VBS, HVCI ou mitigações de CPU | [Marvel Rivals na Steam](https://store.steampowered.com/app/2767030/Marvel_Rivals/) |
| BattlEye, Elytra, ACE (Tencent), nProtect GameGuard, XIGNCODE3, VAC, Blizzard e anticheat próprio do jogo | Nada registrado | nenhuma fonte oficial encontrada |

**Indício a confirmar (FACEIT).** O guia
[PC-Tuning](https://github.com/valleyofdoom/PC-Tuning#spectre-meltdown-and-cpu-microcode)
diz que a mitigação de Meltdown é exigida pelo FACEIT (“required for a minority
of anticheats”), e a
[retriagem de 16/12/2026](varredura-windows.md#retriagem-pela-régua-nova-16122026)
o anota. Não é fonte oficial, e a página do FACEIT respondeu 403, então não entra
na tabela como exigência. Antes de qualquer regra que desligue mitigações de CPU,
é preciso confirmar.

Anticheat fora da tabela, como o Denuvo Anti-Cheat, não tem exigência
registrada. A tabela vinha do código do laboratório
([`trava.rs` no histórico](https://github.com/luansilvadb/frametune/blob/62adbf8/crates/nvt-ambiente/src/trava.rs)).
Uma exigência nova só entra com a frase da fonte oficial.

### Padrão de ajuste novo

O ajuste novo segue o padrão do HAGS (regra `hags-ligado`):

- vem ligado por padrão, sem interruptor e sem aviso na janela;
- o [README da raiz](../README.md) explica o que muda e se só vale depois de
  reiniciar;
- o Desfazer tudo volta ao original.

Vale também para ajuste que reduz a segurança ou que exige reiniciar o PC. O
app só grava; quem reinicia o PC é o usuário.

## Medição

O laboratório (`nvt-medir`, `nvt-sim`, `nvt-bevy` e os crates de apoio) saiu do
repositório em 16/12/2026. Nada precisa ser medido para propor uma regra. O
código está no histórico do git.

Os documentos `candidatos-*.md` e `varredura-*.md` guardam o que foi medido e
pesquisado antes. São registro histórico: onde divergem desta página, vale
esta.

Como propor uma regra: [`CONTRIBUTING.md`](../CONTRIBUTING.md#propor-uma-regra).

# Changelog

Formato [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/), versões em [SemVer](https://semver.org/lang/pt-BR/).
Cada seção vira a nota da release no GitHub. Regras de redação no [CONTRIBUTING.md](CONTRIBUTING.md#como-lançar-uma-versão).

## [Não lançado]

## [0.9.1] - 2026-12-02

*Medição em três APIs*

### Alterado

- O simulador de medição roda em DirectX 11, DirectX 12 e Vulkan.
- O veredito da medição prioriza frametime estável, depois latência e FPS.

### Descartado

- Seis settings DRS globais não melhoraram o frametime nas [medições](https://github.com/luansilvadb/nv-tuner/blob/v0.9.1/regras/candidatos-drs.md).
- P-State 0 forçado não compensa o consumo extra nas [medições](https://github.com/luansilvadb/nv-tuner/blob/v0.9.1/regras/candidatos-atlas.md).

## [0.9.0] - 2026-12-02

*Fila de frames curta*

### Adicionado

- Filtragem de textura em alto desempenho no perfil global, com ganho nas [medições](https://github.com/luansilvadb/nv-tuner/blob/v0.9.0/regras/candidatos-atlas.md).
- Medição automática dos candidatos com simulador 3D, só para desenvolvimento.

### Corrigido

- O modo Ultra de baixa latência agora limita a fila a 1 frame.

### Descartado

- Energia em desempenho máximo e shader cache ilimitado, sem ganho nas [medições](https://github.com/luansilvadb/nv-tuner/blob/v0.9.0/regras/candidatos-atlas.md).

## [0.8.0] - 2026-12-02

*Pós-AtlasOS*

### Adicionado

- O app põe o monitor principal no maior Hz e em RGB completo.
- Desfazer tudo também volta o Hz e a faixa RGB.
- [Candidatos do guia do AtlasOS](https://github.com/luansilvadb/nv-tuner/blob/v0.8.0/regras/candidatos-atlas.md) à espera de medição.

### Alterado

- O nv-tuner passa a ser a pós-configuração NVIDIA do AtlasOS, sem exigi-lo.
- A tarefa do logon aplica só o driver.

### Removido

- A escolha de perfil de qualidade sai e toda regra estável passa a valer.
- A condição `quando.qualidade` nas regras.

## [0.7.0] - 2026-12-02

*Sem sincronismo*

### Removido

- A escolha de sincronismo sai e V-Sync e G-SYNC ficam sempre desligados.
- Os avisos de G-SYNC e VRR.
- A condição `quando.sincronismo` nas regras.

## [0.6.0] - 2026-12-02

*Um app só*

### Alterado

- O nv-tuner virou um executável só, sem serviço nem agente.
- Uma tarefa agendada reaplica os ajustes a cada logon.
- Mudanças feitas no Painel NVIDIA voltam ao plano do app no logon.
- A atualização é conferida ao abrir o app e instalada na hora.
- A interface ficou numa tela só.
- O estado fica em `%ProgramData%\nv-tuner\nv-tuner.json` e o das versões antigas não é lido.
- O DLSS é escolhido pela capacidade da GPU, não pelo modelo.
- Regras não dependem mais da arquitetura da GPU.

### Removido

- Ajustes do Windows e edição de arquivos de jogo.
- Regras experimentais e travas por mudança manual.
- Saúde do PC, limpeza de temporários e medição de partidas.
- A restauração pela desinstalação, substituída pelo Desfazer tudo.

## [0.5.0] - 2026-11-30

*Atualização ao abrir*

### Adicionado

- O app verifica atualizações ao abrir.
- A tela de abertura mostra verificação, download e instalação.

### Alterado

- Código reorganizado, com menos leituras do driver.

### Corrigido

- O aviso do Início não aponta mais para a tela Avançado.

## [0.4.0] - 2026-11-27

*Visual Material 3*

### Alterado

- A interface adota o visual Material 3.
- Perfil, sincronismo e limite de FPS viram botões segmentados.
- Um interruptor liga a otimização automática.
- As preferências globais são salvas sozinhas.
- A busca de jogos varre todas as plataformas ao mesmo tempo.

### Removido

- O menu de filtros da tela Jogos.

### Corrigido

- Uma escolha feita durante um envio não é mais apagada.

## [0.3.2] - 2026-11-27

*Busca de jogos*

### Adicionado

- Busca por nome e filtros na tela Jogos.

### Alterado

- Layout e animações novos no Início, na lateral e em Jogos.
- O painel de desempenho avisa quando não há medições.

## [0.3.1] - 2026-11-26

*Serviço pronto no boot*

### Alterado

- O serviço inicia com o Windows, sem atraso.

### Corrigido

- A detecção confere os processos em execução antes de ler arquivos dos jogos.
- O Início diferencia serviço iniciando, ausente e sem resposta.
- O modo só de informações conclui a busca de jogos na primeira vez.

## [0.3.0] - 2026-11-26

*Interface nova*

### Adicionado

- Interface nova com Início, Jogos e Avançado.
- Boas-vindas na primeira abertura.
- Botão que aplica todas as melhorias recomendadas de uma vez.
- Desfazer tudo e Voltar a ajustar no Início.
- Saúde do PC no Início, só leitura.
- Atalho para a página Inicialização do Windows.
- Limpeza de temporários, desligada nesta versão.
- Modo de demonstração da interface.

### Alterado

- As funções da v0.2.0 ficam no Avançado.
- A tela Jogos mostra um status simples por jogo.
- Protocolo v8, que exige interface, serviço e agente na mesma versão.

## [0.2.0] - 2026-11-26

*Configuração de jogos*

> Chega sozinha a quem tem a v0.1.0.

### Adicionado

- Configuração experimental de jogos, só com Aceitar.
- Gravação só com jogo e Steam fechados, com backup antes.
- Seção Arquivo do jogo no cartão, com reversão individual.
- Crate `nvt-jogocfg` com editores INI e VDF que preservam o arquivo.
- Catálogo de arquivos e chaves em `regras/jogos.toml`.

### Alterado

- Com limite de FPS no jogo, o limite do driver é desligado.
- Jogos proibidos continuam sem escrita em arquivo.
- A conta do jogo é identificada por HMAC, sem revelar o SteamID.
- Protocolo v7.

## [0.1.0] - 2026-11-26

*Competitivo e atualização automática*

> Instale esta versão à mão uma vez. As próximas chegam sozinhas.

### Adicionado

- Base curada de 14 jogos competitivos.
- Orientações do que fazer no menu de cada jogo.
- Taxa de atualização e VRR do monitor na Visão geral.
- Ajustes do Windows do usuário, em aba própria.
- Regras experimentais só valem depois de Aceitar.
- Agente do usuário, sem privilégios, para a camada Windows.
- Nada é gravado com jogo ou anticheat aberto.
- Atualização automática e silenciosa, verificada com Minisign.

### Alterado

- Energia em desempenho máximo só no perfil dos jogos competitivos.
- Restaurar original cobre driver e Windows.
- A pasta de um jogo em execução não é lida.
- Protocolo v6.
- O instalador inclui o agente.

## [0.0.2] - 2026-11-25

*Explicação por jogo*

### Adicionado

- A tela Jogos explica o que foi aplicado em cada jogo.

### Alterado

- A tela Jogos usa os dados do serviço.
- Protocolo v3.
- GitHub Actions sem Node 20.

<p align="center">
  <img src="https://raw.githubusercontent.com/luansilvadb/nv-tuner/v0.0.2/docs/ui-capturas/jogos.png" width="720" alt="Tela Jogos">
</p>

## [0.0.1] - 2026-11-25

*Primeira versão pública*

### Adicionado

- Detecção da GPU e dos jogos instalados.
- Regras declarativas em TOML.
- Serviço do Windows que aplica e vigia o perfil do driver.
- Interface em GPUI com restauração do estado original.
- Instalador MSI.

[Não lançado]: https://github.com/luansilvadb/nv-tuner/compare/v0.9.1...HEAD
[0.9.1]: https://github.com/luansilvadb/nv-tuner/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.6.0...v0.8.0
[0.7.0]: https://github.com/luansilvadb/nv-tuner/commit/8a72a8f
[0.6.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/luansilvadb/nv-tuner/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/luansilvadb/nv-tuner/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/luansilvadb/nv-tuner/compare/v0.0.2...v0.1.0
[0.0.2]: https://github.com/luansilvadb/nv-tuner/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/luansilvadb/nv-tuner/releases/tag/v0.0.1

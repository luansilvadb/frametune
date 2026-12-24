# Changelog

Versões em [SemVer](https://semver.org/lang/pt-BR/).
Cada seção vira a nota da release no GitHub. Regras de redação no [CONTRIBUTING.md](CONTRIBUTING.md#como-lançar-uma-versão).

## [Não lançado]

## [0.17.3] - 2026-12-24

- Código sem uso sai do app, sem mudar o funcionamento.

## [0.17.2] - 2026-12-23

- As releases deixam de trazer arquivos de assinatura.
- O app continua se atualizando sozinho ao abrir.
- Os ajustes voltam sozinhos alguns minutos depois de instalar um driver NVIDIA.
- Em notebook, os ajustes do logon também são aplicados na bateria.

## [0.17.1] - 2026-12-17

- O app deixa de exigir assinatura para instalar atualizações.
- O tamanho e o SHA-256 do instalador continuam sendo conferidos.
- Quem pular esta versão precisa instalar a próxima à mão.

## [0.17.0] - 2026-12-16

- O app corrige opções do driver NVIDIA deixadas ruins por guias e programas.
- O Resizable BAR volta ao que a NVIDIA definiu para cada jogo.
- Shader cache desligado num jogo ou muito pequeno volta ao padrão.
- Antialiasing e supersampling de transparência forçados voltam ao padrão.
- FXAA forçado em tudo e suavização SILK alta são desfeitos.
- No notebook, o jogo forçado na GPU integrada volta ao padrão.
- A correção do P-State 0 forçado vale depois de reiniciar o PC.
- O Desfazer tudo volta essas correções.

## [0.16.0] - 2026-12-16

- O app avisa quando a memória roda abaixo da velocidade do kit.
- O aviso pede para ligar o XMP ou o EXPO na BIOS.
- O app não mexe na BIOS.
- Em notebook ou na dúvida, o aviso não aparece.

## [0.15.0] - 2026-12-16

- O app funciona sem placa NVIDIA e ajusta só o Windows.
- O app liga as Otimizações para jogos em janela do Windows.
- O app corrige valores do Windows que fazem mal para jogo, se mudados.
- Modo de Jogo, TRIM e arquivo de paginação desligados voltam a ligados.
- Opções de depuração da GPU, do kernel e do boot voltam ao padrão.
- Foco, filas de mouse e teclado e energia da CPU também são corrigidos.
- Nos Ryzen X3D de dois CCDs, o plano de energia volta ao Equilibrado.
- Alguns desses ajustes valem só depois de reiniciar o PC.
- O Desfazer tudo volta esses ajustes.

## [0.14.0] - 2026-12-16

- O app deixa de forçar o modelo do DLSS.
- O app deixa de pôr a GPU em desempenho máximo nos jogos competitivos.
- A energia da GPU nesses jogos volta ao valor de antes do app.
- A filtragem de textura volta ao valor de antes do app.
- O app deixa de forçar os indicadores de VRR, MFAA e triple buffering.
- O app deixa de criar perfis de jogo no driver.
- A dica do Reflex agora explica a troca, em vez de mandar ligar.
- As outras dicas por jogo saem da janela.
- O catálogo de jogos foi corrigido, e o Dota 2 aparece com Reflex.

## [0.13.0] - 2026-12-12

- O app liga o agendamento de GPU acelerado por hardware do Windows, se estiver desligado.
- Esse ajuste vale depois de reiniciar o PC e volta no Desfazer tudo.

## [0.12.1] - 2026-12-04

- As regras foram revistas com um simulador novo, sem mudar o que o app aplica.

## [0.12.0] - 2026-12-03

- O Desfazer tudo também volta ajustes do Windows que o app vier a aplicar.
- Regras novas podem ajustar o Windows, além do driver e da tela.
- Medição dos candidatos mais rápida e com critério mais rígido.
- A medição avalia a latência da entrada até a tela.

## [0.11.2] - 2026-12-03

- Abrir o app de novo traz a janela aberta em vez de abrir outra.

## [0.11.1] - 2026-12-03

- O app busca atualizações no repositório novo, luansilvadb/frametune.
- A release traz também o instalador com o nome FrameTune.
- O aviso do instalador descreve a tarefa agendada no lugar de um serviço.

## [0.11.0] - 2026-12-03

- O app agora se chama FrameTune.
- Logo novo, com um F no lugar do n.

## [0.10.4] - 2026-12-03

- A versão do app aparece na barra de título.

## [0.10.3] - 2026-12-03

- O nv-tuner abre sozinho ao terminar de instalar, atualizar ou reparar.
- Se uma atualização falhar ou for cancelada, a versão anterior abre de novo.

## [0.10.2] - 2026-12-03

- Só a lista de jogos rola, com status, Limite de FPS e busca sempre visíveis.

## [0.10.1] - 2026-12-03

- Jogos da Steam com executável fora do padrão, como Where Winds Meet, aparecem na lista.
- A versão de avaliação de um jogo não é mais escolhida no lugar do jogo completo.

## [0.10.0] - 2026-12-02

- A janela segue o visual do Windows 11, com uma cor de destaque só.
- A janela ajusta a altura ao conteúdo.
- O Limite de FPS vira um seletor, e as dicas de cada jogo abrem e fecham.
- Busca por nome na lista de jogos.
- Desfazer tudo pede confirmação numa caixa de diálogo.
- A lista de jogos mostra o ícone oficial de cada jogo.

## [0.9.1] - 2026-12-02

- O simulador de medição roda em DirectX 11, DirectX 12 e Vulkan.
- O veredito da medição prioriza frametime estável, depois latência e FPS.
- Seis settings DRS globais ficam de fora, sem ganho de frametime.
- P-State 0 forçado fica de fora pelo consumo extra.

## [0.9.0] - 2026-12-02

- Filtragem de textura em alto desempenho entra no perfil global, com ganho medido.
- Nova medição automática dos candidatos com simulador 3D, só para desenvolvimento.
- O modo Ultra de baixa latência agora limita a fila a 1 frame.
- Energia em desempenho máximo e shader cache ilimitado ficam de fora, sem ganho medido.

## [0.8.0] - 2026-12-02

- O app põe o monitor principal no maior Hz e em RGB completo.
- Desfazer tudo também volta o Hz e a faixa RGB.
- Os candidatos do guia do AtlasOS aguardam medição.
- O nv-tuner passa a ser a pós-configuração NVIDIA do AtlasOS, sem exigi-lo.
- A tarefa do logon aplica só o driver.
- A escolha de perfil de qualidade saiu e toda regra estável passa a valer.
- Regras não aceitam mais a condição `quando.qualidade`.

## [0.7.0] - 2026-12-02

- A escolha de sincronismo saiu e V-Sync e G-SYNC ficam sempre desligados.
- Os avisos de G-SYNC e VRR saíram.
- Regras não aceitam mais a condição `quando.sincronismo`.

## [0.6.0] - 2026-12-02

- O nv-tuner virou um executável só, sem serviço nem agente.
- Uma tarefa agendada reaplica os ajustes a cada logon.
- Mudanças feitas no Painel NVIDIA voltam ao plano do app no logon.
- A atualização é conferida ao abrir o app e instalada na hora.
- A interface ficou numa tela só.
- O estado fica em `%ProgramData%\nv-tuner\nv-tuner.json` e o das versões antigas não é lido.
- O DLSS é escolhido pela capacidade da GPU, não pelo modelo.
- Regras não dependem mais da arquitetura da GPU.
- Saem os ajustes do Windows e a edição de arquivos de jogo.
- Saem as regras experimentais e as travas por mudança manual.
- Saem a saúde do PC, a limpeza de temporários e a medição de partidas.
- Desfazer tudo substitui a restauração pela desinstalação.

## [0.5.0] - 2026-11-30

- O app verifica atualizações ao abrir.
- A tela de abertura mostra verificação, download e instalação.
- Código reorganizado, com menos leituras do driver.
- O aviso do Início não aponta mais para a tela Avançado.

## [0.4.0] - 2026-11-27

- A interface adota o visual Material 3.
- Perfil, sincronismo e limite de FPS viram botões segmentados.
- Um interruptor liga a otimização automática.
- As preferências globais são salvas sozinhas.
- A busca de jogos varre todas as plataformas ao mesmo tempo.
- O menu de filtros da tela Jogos saiu.
- Uma escolha feita durante um envio não é mais apagada.

## [0.3.2] - 2026-11-27

- A tela Jogos ganhou busca por nome e filtros.
- Layout e animações novos no Início, na lateral e em Jogos.
- O painel de desempenho avisa quando não há medições.

## [0.3.1] - 2026-11-26

- O serviço inicia com o Windows, sem atraso.
- A detecção confere os processos em execução antes de ler arquivos dos jogos.
- O Início diferencia serviço iniciando, ausente e sem resposta.
- O modo só de informações conclui a busca de jogos na primeira vez.

## [0.3.0] - 2026-11-26

- Interface nova com Início, Jogos e Avançado.
- Boas-vindas na primeira abertura.
- Botão que aplica todas as melhorias recomendadas de uma vez.
- Desfazer tudo e Voltar a ajustar no Início.
- Saúde do PC no Início, só leitura.
- Atalho para a página Inicialização do Windows.
- Limpeza de temporários, desligada nesta versão.
- Modo de demonstração da interface.
- As funções da v0.2.0 ficam no Avançado.
- A tela Jogos mostra um status simples por jogo.
- Protocolo v8, que exige interface, serviço e agente na mesma versão.

## [0.2.0] - 2026-11-26

> Chega sozinha a quem tem a v0.1.0.

- Configuração experimental de jogos, só com Aceitar.
- Gravação só com jogo e Steam fechados, com backup antes.
- Seção Arquivo do jogo no cartão, com reversão individual.
- Crate `nvt-jogocfg` com editores INI e VDF que preservam o arquivo.
- Catálogo de arquivos e chaves em `regras/jogos.toml`.
- Com limite de FPS no jogo, o limite do driver é desligado.
- Jogos proibidos continuam sem escrita em arquivo.
- A conta do jogo é identificada por HMAC, sem revelar o SteamID.
- Protocolo v7.

## [0.1.0] - 2026-11-26

> Instale esta versão à mão uma vez. As próximas chegam sozinhas.

- Base curada de 14 jogos competitivos.
- Orientações do que fazer no menu de cada jogo.
- Taxa de atualização e VRR do monitor na Visão geral.
- Ajustes do Windows do usuário, em aba própria.
- Regras experimentais só valem depois de Aceitar.
- Agente do usuário, sem privilégios, para a camada Windows.
- Nada é gravado com jogo ou anticheat aberto.
- Atualização automática e silenciosa, verificada com Minisign.
- Energia em desempenho máximo só no perfil dos jogos competitivos.
- Restaurar original cobre driver e Windows.
- A pasta de um jogo em execução não é lida.
- Protocolo v6.
- O instalador inclui o agente.

## [0.0.2] - 2026-11-25

- A tela Jogos explica o que foi aplicado em cada jogo.
- A tela Jogos usa os dados do serviço.
- Protocolo v3.
- GitHub Actions sem Node 20.

## [0.0.1] - 2026-11-25

- Detecção da GPU e dos jogos instalados.
- Regras declarativas em TOML.
- Serviço do Windows que aplica e vigia o perfil do driver.
- Interface em GPUI com restauração do estado original.
- Instalador MSI.

[Não lançado]: https://github.com/luansilvadb/frametune/compare/v0.17.3...HEAD
[0.17.3]: https://github.com/luansilvadb/frametune/releases/tag/v0.17.3
[0.17.2]: https://github.com/luansilvadb/frametune/releases/tag/v0.17.2
[0.17.1]: https://github.com/luansilvadb/frametune/releases/tag/v0.17.1
[0.17.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.17.0
[0.16.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.16.0
[0.15.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.15.0
[0.14.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.14.0
[0.13.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.13.0
[0.12.1]: https://github.com/luansilvadb/frametune/releases/tag/v0.12.1
[0.12.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.12.0
[0.11.2]: https://github.com/luansilvadb/frametune/releases/tag/v0.11.2
[0.11.1]: https://github.com/luansilvadb/frametune/releases/tag/v0.11.1
[0.11.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.11.0
[0.10.4]: https://github.com/luansilvadb/frametune/releases/tag/v0.10.4
[0.10.3]: https://github.com/luansilvadb/frametune/releases/tag/v0.10.3
[0.10.2]: https://github.com/luansilvadb/frametune/releases/tag/v0.10.2
[0.10.1]: https://github.com/luansilvadb/frametune/releases/tag/v0.10.1
[0.10.0]: https://github.com/luansilvadb/frametune/releases/tag/v0.10.0

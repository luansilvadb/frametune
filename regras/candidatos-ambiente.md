# Candidatos de ambiente fora do catálogo

**16/12/2026.** Ajustes que não estão nas 89 linhas de
[`varredura-windows.md`](varredura-windows.md), pesquisados pela régua de
[`direcao.md`](direcao.md) e revisados. O que se devolve segue a
[decisão 20](direcao.md#versão-0150). O relatório completo fica em
`local/pesquisa/ambiente-novos.md` (fora do git).

As fontes são da web, mais leituras de consulta num Windows 11 build 26300
(`ntoskrnl.exe` 10.0.26100.10248). Nada foi medido em jogo e nada foi gravado no
Windows.

## Resultado

- **Nenhum ajuste novo entra.** Nenhum tem ganho em jogo medido por duas fontes
  e sem ressalva.
- **Dois padrões a devolver:** arquivo de paginação e TRIM. IPv6 e autotuning de
  TCP são neutros: o app não mexe.
- **Checagem de pré-voo da BIOS** (0.16.0): entrou só o XMP/EXPO
  ([detalhe](#bios-checagem-de-pré-voo)).
- **L2/L3 por registro é [mito](#l2-e-l3-pelo-registro-mito).**

## Candidatos

Vereditos: **DEVOLVE** (volta ao padrão quem está no valor que faz mal), **NÃO
MEXE** (neutro), **BIOS** (o app não grava; no máximo avisa), **NÃO ENTRA** e
**FORA** (mexe no jogo ou na imagem).

| # | Candidato | Veredito | Motivo | Fontes |
|---|---|---|---|---|
| 1 | Arquivo de paginação | **DEVOLVE** (se desligado) | Sem ele, o limite de memória confirmada fica abaixo da RAM, e há jogo que fecha | [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/how-to-determine-the-appropriate-page-file-size-for-64-bit-versions-of-windows), [Intel](https://www.intel.com/content/www/us/en/support/articles/000093917/graphics.html), [Windows Latest](https://www.windowslatest.com/2026/10/23/should-you-turn-off-the-page-file-on-a-32gb-pc-heres-what-microsoft-actually-recommends-k4l9/) |
| 2 | TRIM | **DEVOLVE** (se desligado) | Vem ligado no NTFS | [Microsoft](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/fsutil-behavior) |
| 3 | IPv6 (`DisabledComponents`) | NÃO MEXE | Neutro por decisão do dono; a Microsoft não recomenda desligar | [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/configure-ipv6-in-windows) |
| 4 | TCP: autotuning e `CUBIC` | NÃO MEXE | Neutro por decisão do dono; é vazão de download, não latência em jogo | [Microsoft](https://learn.microsoft.com/en-us/windows-server/networking/technologies/network-subsystem/net-sub-performance-tuning-nics), [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/receive-window-auto-tuning-for-http) |
| 5 | Plano de energia Equilibrado | ver a linha 44 | Repete a [linha 44](varredura-windows.md#retriagem-pela-régua-nova-16122026): devolve só em X3D de dois CCDs | [Notebookcheck](https://www.notebookcheck.net/AMD-Ryzen-9-9950X3D-Review-Ryzen-7-9800X3D-levels-of-gaming-performance-and-power-efficiency-for-50-markup-over-the-Ryzen-9-9950X.976049.0.html), [ComputerBase](https://www.computerbase.de/artikel/prozessoren/amd-ryzen-9-7950x3d-test.83096/seite-2) |
| 6 | XMP/EXPO | **BIOS** (0.16.0) | Ganho real e modesto; entrou | [abaixo](#xmpexpo) |
| 7 | Um pente de memória só | **BIOS** (candidato) | Perda medida; com a mesma capacidade, uma fonte só | [abaixo](#candidatos-sem-as-2-fontes) |
| 8 | Resizable BAR | **BIOS** (candidato, só Intel Arc) | Só a Intel recomenda e falta detecção; em outras placas o resultado é misto | [abaixo](#resizable-bar) |
| 9 | CPPC e driver de chipset em X3D de dois CCDs | **BIOS** (candidato) | Dá para detectar; falta medição isolada | [abaixo](#candidatos-sem-as-2-fontes) |
| 10 | SMT / Hyper-Threading | sem linha de guia | Resultado misto; manter o padrão | [abaixo](#smt--hyper-threading) |
| 11 | `SecondLevelDataCache` / `ThirdLevelDataCache` | NÃO ENTRA (mito) | O Windows atual não lê | [abaixo](#l2-e-l3-pelo-registro-mito) |
| 12 | Recall | NÃO ENTRA | Só em PC Copilot+, por adesão; sem medição em jogo | [Microsoft](https://learn.microsoft.com/en-us/windows/client-management/manage-recall), [políticas](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-windowsai) |
| 13 | Click to Do | NÃO ENTRA | Sem medição | [Microsoft](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-windowsai) |
| 14 | Indexação semântica | NÃO ENTRA | Sem medição e sem fonte de quando roda | nenhuma aberta |
| 15 | Gaming Copilot (Game Bar) | NÃO ENTRA | Um teste só, sem método; sem chave documentada | [Notebookcheck](https://www.notebookcheck.net/Microsoft-s-Gaming-Copilot-AI-not-only-raises-privacy-concerns-but-also-impacts-performance.1145586.0.html) |
| 16 | Low Latency Profile (2026) | NÃO ENTRA | Age na interface do Windows, não no jogo | [Pureinfotech](https://pureinfotech.com/windows-11-low-latency-profile-gaming-performance/) |
| 17 | Advanced Shader Delivery | NÃO ENTRA | É automático; não há o que gravar | [Microsoft](https://blogs.windows.com/windowsexperience/2026/12/09/windows-pc-gaming-in-2026-more-playing-less-waiting/) |
| 18 | Delivery Optimization | NÃO ENTRA | Já limita a banda; sem medição de ping em jogo | [referência](https://learn.microsoft.com/en-us/windows/deployment/do/waas-delivery-optimization-reference), [FAQ](https://learn.microsoft.com/en-us/windows/deployment/do/waas-delivery-optimization-faq) |
| 19 | Windows Update durante o jogo | NÃO ENTRA | O Modo de Jogo cobre drivers e avisos; o resto não tem medição | [Windows Latest](https://www.windowslatest.com/2026/12/12/every-time-a-windows-update-nagged-you-mid-match-game-mode-was-supposed-to-stop-it-and-eight-years-later-microsoft-says-it-will-make-windows-11-gaming-less-interruptive-in-2027/) |
| 20 | Inicialização rápida e hibernação | NÃO ENTRA | Sem medição em jogo | [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-client/setup-upgrade-and-drivers/fast-startup-causes-system-hibernation-shutdown-fail), [Microsoft](https://learn.microsoft.com/en-us/windows-hardware/test/weg/delivering-a-great-startup-and-shutdown-experience) |
| 21 | Sensor de Armazenamento | NÃO ENTRA | Desligado por padrão; nada indica que apague o shader cache | [Microsoft](https://support.microsoft.com/en-us/windows/manage-drive-space-with-storage-sense-654f6ada-7bfc-45e5-966b-e24aded96ad5) |
| 22 | DirectStorage / BypassIO | NÃO ENTRA | Não há ajuste a gravar | [Microsoft (BypassIO)](https://learn.microsoft.com/en-us/windows-hardware/drivers/ifs/bypassio) |
| 23 | Driver NVMe nativo (`nvmedisk.sys`) | NÃO ENTRA | Sem suporte no cliente; há relato de dano | [GigXP](https://gigxp.com/windows-11-native-nvme-driver/) |
| 24 | Desligar BitLocker | NÃO ENTRA | Sem medição em jogo; reduz a segurança; a volta é demorada | [Microsoft](https://techcommunity.microsoft.com/blog/windows-itpro-blog/announcing-hardware-accelerated-bitlocker/4474609) |
| 25 | Interrupt Moderation da placa de rede | NÃO ENTRA | Sem medição em jogo ([detalhe](#tcp-optimizer-17122026)) | [Microsoft](https://learn.microsoft.com/en-us/windows-server/networking/technologies/network-subsystem/net-sub-performance-tuning-nics) |
| 26 | RSS e offloads | NÃO ENTRA | O padrão é o recomendado | [Microsoft](https://learn.microsoft.com/en-us/windows-server/networking/technologies/network-subsystem/net-sub-performance-tuning-nics) |
| 27 | Energy Efficient Ethernet | NÃO ENTRA | Defeito de placas específicas; a solução é o driver | [Tom's Hardware](https://www.tomshardware.com/news/intel-patches-stuttering-ethernet-issues-but-its-just-a-workaround-for-now) (só título e trecho) |
| 28 | Wi-Fi: busca de redes em segundo plano | NÃO ENTRA | Falta prova de que a API tira os picos no Windows 11; rever se o vigia voltar | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/ne-wlanapi-wlan_intf_opcode), [Jaisinghani](https://arxiv.org/pdf/1807.05523), [Moonlight #1839](https://github.com/moonlight-stream/moonlight-qt/issues/1839) |
| 29 | PCIe ASPM | NÃO ENTRA | Nenhuma medição controlada | nenhuma externa (só leitura local) |
| 30 | Ligar BBR2 | NÃO ENTRA | Sem efeito esperado em jogo; há relato de apps quebrados | [Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/3879946/fix-bbr2-bugs-on-windows-11) (comunidade) |
| 31 | Intel híbrido: políticas de agendamento | NÃO ENTRA | O Thread Director é automático; sem medição | [Intel](https://cdrdv2-public.intel.com/845102/Intel-Core-Ultra-200S-Field-Update-2.pdf), [GamersNexus](https://gamersnexus.net/cpus/get-it-together-intel-core-ultra-9-285k-cpu-review-benchmarks-vs-7800x3d-9950x-more) |
| 32 | Intel APO | NÃO ENTRA | Programa do fabricante, por jogo | [Guru3D](https://www.guru3d.com/story/intel-expands-apo-game-support-for-arrow-lake-cpus-with-up-to-fps-gains/) (só trecho) |
| 33 | Intel Binary Optimization Tool | FORA | Reescreve o código do jogo em execução | [Intel](https://www.intel.com/content/www/us/en/gaming/binary-optimization-tool.html), [suporte](https://www.intel.com/content/www/us/en/support/articles/000102604/processors.html) |
| 34 | Auto SR | FORA | Muda a imagem, que fica com o jogador | [Microsoft](https://support.microsoft.com/en-us/windows/automatic-super-resolution-5d6d95fa-cc02-4673-b62c-2c50f06385aa) |

### Os dois a devolver

Não foi testado.

| Candidato | Quando agir | O que gravar | Vale | Cuidado |
|---|---|---|---|---|
| Arquivo de paginação | não há arquivo de paginação | `Win32_ComputerSystem.AutomaticManagedPagefile` ligado ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-computersystem)) | após reiniciar (não conferido em documento) | ocupa disco |
| TRIM | `fsutil behavior query DisableDeleteNotify` mostra desligado | `fsutil behavior set DisableDeleteNotify 0` | sem reiniciar | a Microsoft avisa que alguns dispositivos podem ficar mais lentos com o TRIM ligado |

Um tamanho fixo de arquivo de paginação fica como está: a decisão 20 cita o
arquivo **desligado**.

## L2 e L3 pelo registro: mito

**O Windows atual ignora `SecondLevelDataCache` e `ThirdLevelDataCache`** (DWORD
em `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management`).

- Os dois nomes não aparecem, em UTF-16 nem em ASCII, no kernel nem nos 4.721
  arquivos `.exe`, `.dll`, `.sys` e `.efi` verificados em `System32`,
  `System32\drivers` e `System32\Boot` (build 26300).
- Controle do método: no mesmo kernel, `DisablePagingExecutive` e
  `GlobalTimerResolutionRequests` aparecem e têm referências de código.
- O [KB Q183063](https://jeffpar.github.io/kbarchive/kb/183/Q183063/) (cópia)
  trata do Windows NT 4.0 e diz que o valor só serve para L2 de mapeamento
  direto, que o Pentium II e os posteriores não têm.
- Limite: busca por texto simples, válida para essa build.

## TCP Optimizer (17/12/2026)

**Nada do TCP Optimizer (SpeedGuide) entra no FrameTune.** Ele ajusta TCP, e os
jogos competitivos conferidos usam UDP. Foram analisados o guia dele para jogos e
o artigo Gaming Tweaks, do mesmo site ([decisão 32](direcao.md#manutenção)).

| Ajuste | Veredito | Motivo | Fonte |
|---|---|---|---|
| `SystemResponsiveness` = 0 | NÃO ENTRA | Não muda nada: a Microsoft trata valores abaixo de 10 como 20, o padrão | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service) |
| `TCPNoDelay` = 1 no registro da interface | NÃO ENTRA | O nome não aparece no `tcpip.sys` (pesquisa de 16/12); quem desliga o Nagle é o próprio programa, por socket | [linha 77](varredura-windows.md#retriagem-pela-régua-nova-16122026) |
| `TcpAckFrequency` = 1 | NÃO ENTRA | É lido, mas só vale para TCP; a Microsoft não recomenda mudar sem estudo | [Microsoft](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/registry-entry-control-tcp-acknowledgment-behavior) |
| LSO e RSC desligados | NÃO ENTRA | São recursos de TCP e não mexem no tráfego UDP | — |
| `NetworkThrottlingIndex` desligado | NÃO MEXE | Sem ganho comprovado em jogo; num teste independente, as DPCs do `ndis.sys` ficaram mais longas. Neutro pela [decisão 20](direcao.md#versão-0150): o app não grava nem devolve | [djdallmann](https://djdallmann.github.io/GamingPCSetup/CONTENT/RESEARCH/NETWORK) |
| CTCP no lugar do CUBIC | NÃO ENTRA | O autor do TCP Optimizer diz, nos comentários do próprio guia, que os dois são parecidos em latência | [guia](https://web.archive.org/web/20260211013031/https://www.speedguide.net/faq/35.-what-are-the-best-tcp-optimizer-settings-for-gaming-474) |
| ECN ligado | NÃO ENTRA | O artigo avisa que alguns jogos da EA com login não o suportam | [Gaming Tweaks](https://web.archive.org/web/20260817234410/https://www.speedguide.net/articles/gaming-tweaks-5812) |
| Interrupt Moderation desligado | NÃO ENTRA | Sem medição em jogo e com custo de CPU | [abaixo](#interrupt-moderation) |

**Limites:**

- Não foi achado teste controlado do TCP Optimizer no Windows 11, nem a favor nem
  contra.
- O SpeedGuide recusou a leitura automática (403). Os dois textos foram lidos em
  cópia do Internet Archive:
  [guia](https://web.archive.org/web/20260211013031/https://www.speedguide.net/faq/35.-what-are-the-best-tcp-optimizer-settings-for-gaming-474)
  e
  [Gaming Tweaks](https://web.archive.org/web/20260817234410/https://www.speedguide.net/articles/gaming-tweaks-5812).
- Nada foi medido pelo projeto.

**O que reabre o assunto:** um teste sério com números, ou um jogo que use TCP,
como alguns MMOs. No caso do jogo, só o `TcpAckFrequency` merece análise.

### Interrupt Moderation

**Desligar baixa a latência, mas custa CPU.** O ajuste só aparece no artigo
Gaming Tweaks.

- A [Microsoft](https://learn.microsoft.com/en-us/windows-server/networking/technologies/network-subsystem/net-sub-performance-tuning-nics)
  e a [Intel](https://edc.intel.com/content/www/br/pt/design/products/ethernet/appnote-perf-tuning-guide-700-800-series-windows/%E2%80%8Binterrupt-moderation)
  confirmam os dois efeitos. A Microsoft fala em microssegundos e diz que o
  ajuste não reduz o tempo do pacote em trânsito.
- Não foi achada medição em jogo.
- Num [teste independente](https://djdallmann.github.io/GamingPCSetup/CONTENT/RESEARCH/NETWORK)
  (Windows 10 1909, placa Intel Gigabit CT, TCP a mais de 900 Mbps por 30 s),
  desligado gerou 2.650.000 interrupções e DPCs, contra 180.000 no nível médio. O
  autor concluiu que o médio atrapalha menos o jogo.
- Mudar costuma exigir reiniciar a placa de rede.

**Exceção, como conserto e não como otimização:** há relato de placa Realtek
2.5GbE travando sob carga com a opção ligada, resolvido ao desligar
([fórum da Lenovo](https://forums.lenovo.com/t5/Gaming-Desktops/Lenovo-Legion-%E2%80%93-Realtek-Gaming-2-5GbE-freezes-under-network-load-when-Interrupt-Moderation-is-enable/m-p/10045108),
lido só em resumo de busca).

## BIOS (checagem de pré-voo)

O app não grava nada: detecta e mostra uma linha de guia só quando acha o
problema ([decisão 10](direcao.md#como-o-app-trabalha)). Não há Desfazer.

Na 0.16.0 entrou só o [XMP/EXPO](#xmpexpo). O resto ficou fora pela régua:

- [Resizable BAR](#resizable-bar) nas Intel Arc: só a própria Intel recomenda, e
  não há método de detecção validado.
- [Um pente só e CPPC](#candidatos-sem-as-2-fontes) em X3D de dois CCDs: sem as
  2 fontes.
- [SMT](#smt--hyper-threading): resultado misto, sem linha de guia.

### XMP/EXPO

**Ganho de cerca de 4–5% sem X3D e de 1–2% com X3D.** A linha de guia não deve
prometer número grande.

| Fonte | Comparação | FPS médio | 1% low |
|---|---|---|---|
| [ComputerBase](https://www.computerbase.de/artikel/prozessoren/ryzen-5-9600x-ryzen-7-9700x-gaming-benchmark-test.89073/seite-3), 9700X | DDR5-5600 → 6000 | +3,9% | +2,1% |
| [ComputerBase](https://www.computerbase.de/artikel/prozessoren/ryzen-5-9600x-ryzen-7-9700x-gaming-benchmark-test.89073/seite-3), 9600X | DDR5-5600 → 6000 | +3,6% | +2,2% |
| [Tom's Hardware](https://www.tomshardware.com/pc-components/ddr5/testing-memory-speeds-on-the-ryzen-9-9900x-and-ryzen-7-9800x3d-from-jedec-to-8000-mt-s-is-buying-faster-ram-worth-it), 9900X e 9800X3D | 4800 → 6000 | cerca de +5% e +1,5% | não lido |
| [Slides da AMD (Club386)](https://www.club386.com/amd-claims-ddr5-speed-has-practically-no-effect-on-ryzen-7-9850x3d-gaming-performance/), 9850X3D | 4800 → 6000 | +0,2% a +1,6% | não informado |

Não há, entre as páginas abertas, medição atual de DDR4 sem XMP no AM4. O perfil
é overclock de memória e pode não estabilizar em alguns PCs.

**Entrou na 0.16.0.** O app lê o
[SMBIOS](https://www.dmtf.org/sites/default/files/standards/documents/DSP0134_3.8.0.pdf)
pelo Windows (`GetSystemFirmwareTable`), sem WMI. É só leitura.

- **Tipo 3** (chassi): diz se o PC é um notebook.
- **Tipo 2** (placa-mãe): o modelo cita o chipset.
- **Tipo 17** (memória): geração, formato, velocidade em uso (`Configured Memory
  Speed`) e part number de cada módulo.
- **Velocidade vendida:** sai do part number
  ([`part_number.rs`](../crates/nv-tuner/src/deteccao/part_number.rs)), só em
  formatos confirmados em fonte oficial do fabricante.
- **Aviso:** só com a velocidade em uso abaixo de 95% da vendida
  ([`xmp.rs`](../crates/nv-tuner/src/deteccao/xmp.rs)).
- **Não basta comparar com `Speed`.** Esse campo é a velocidade máxima que a BIOS
  informa. Se ela puser o valor JEDEC, os dois ficam iguais com o XMP desligado.

O app fica calado:

- em notebook, com SODIMM ou memória soldada, ou sem o tipo do chassi;
- em placa Intel cujo chipset trava a memória (alguns entram na lista por
  precaução, sem fonte oficial);
- com kit misto: marca, velocidade vendida ou velocidade em uso diferentes;
- com três ou quatro módulos DDR5;
- com código desconhecido;
- com velocidade em uso fora da faixa esperada: 2100 a 3200 no DDR4 e 3600 a
  5600 no DDR5.

**Marcas reconhecidas**, só em módulo de desktop:

- Corsair;
- Kingston FURY e HyperX;
- TeamGroup T-Force;
- Patriot Viper;
- G.Skill, pelo código do kit ou pelo de um pente;
- Crucial Pro, só DDR5;
- ADATA XPG.

**Ficaram de fora:**

- **Crucial Ballistix (DDR4):** saiu de catálogo e, na conferência de 16/12,
  nenhuma página oficial dela pôde ser lida.
- SODIMM, memória de servidor e módulo sem XMP/EXPO, como os de Samsung, SK hynix
  e Micron, a Crucial básica e a linha Value da G.Skill.

**Ressalva.** O SMBIOS traz o código gravado no módulo, que pode ser diferente do
código de venda. Há indícios de códigos curtos em módulos Kingston (ex.:
`KF3200C16D4/8GX`). Nesses casos o app fica calado. Que o módulo grava o código
de venda está visto em três casos:

- no Corsair DDR5 e na G.Skill (esta por pente), em capturas oficiais;
- num Crucial Ballistix lido num PC real, que acrescenta a revisão
  (`BLS4G4D240FSB.8FBD2`).

Nas outras marcas, não está visto.

### Resizable BAR

**Só Intel Arc, e ficou fora da 0.16.0.** A [Intel](https://www.intel.com/content/www/us/en/support/articles/000090831/graphics.html)
diz que ligar pode melhorar o desempenho das Arc; pede CSM desligado e "Above 4G
Decoding". Fora da Arc o resultado é misto: numa RX 7900 XT em Windows 10
([Club386](https://www.club386.com/resizable-bar-on-or-off/)), de −4,1% a +17,5%
na média e de −9,5% a +16,8% no 1% low. Falta validar como detectar. A fonte a
favor nas Arc é só a própria Intel.

### SMT / Hyper-Threading

**Resultado misto: manter o padrão.** No 9950X3D, ligar ou desligar fez pouca
diferença no geral; alguns jogos ganham sem SMT e outros perdem
([RedGamingTech](https://redgamingtech.com/?p=17011)).

### Candidatos sem as 2 fontes

**Um pente de memória só.** Detectável pela contagem de módulos em desktop
(memória soldada pode enganar). Resolver custa comprar um pente.

- **Ressalva da revisão:** a perda de 26% no 1% low (Hogwarts Legacy, 4K)
  compara 16 GB num pente com 32 GB em dois. Com 32 GB num pente, a perda ali cai
  para 6%, e a média empata
  ([PC Gamer](https://www.pcgamer.com/hardware/memory/single-channel-dram-is-bad-news-for-pc-gaming-but-depending-on-what-cpu-you-have-its-not-actually-as-awful-as-you-might-think/),
  9950X3D, RTX 5090).
- No mesmo teste, com 32 GB, a média a 4K empata (até cerca de 2%) em 4 dos 6
  jogos e cai 4% no Spider-Man Remastered e 8% no Baldur's Gate 3. Em 1080p no
  mínimo, o 1% low do Baldur's Gate 3 cai 14%.
- O [ComputerBase](https://www.computerbase.de/artikel/arbeitsspeicher/ram-ein-modul-ryzen-9000x3d.95882/)
  (9850X3D, 720p) mediu 5% menos FPS médio e frametimes 8% piores, também
  comparando 16 GB num pente com 32 GB em dois.

**CPPC e driver de chipset em X3D de dois CCDs.** O CPPC aparece no evento 55 de
`Microsoft-Windows-Kernel-Processor-Power`; o driver 3D V-Cache Performance
Optimizer vem no chipset da AMD
([Notebookcheck](https://www.notebookcheck.net/AMD-Ryzen-9-9950X3D-Review-Ryzen-7-9800X3D-levels-of-gaming-performance-and-power-efficiency-for-50-markup-over-the-Ryzen-9-9950X.976049.0.html)),
e o nome do serviço precisa ser conferido num PC com essa CPU. Falta medição
isolada de CPPC desligado.

## Falhas que a revisão apontou no relatório

- **Recall.** O relatório não sabia se desligar apaga as capturas. Apaga: a
  [Microsoft](https://learn.microsoft.com/en-us/windows/client-management/manage-recall)
  diz que as capturas salvas são apagadas, o que o Desfazer não traz de volta, e
  que remover o Recall exige reiniciar.
- **DirectStorage.** O item 22 não traz os requisitos do DirectStorage; só trata
  do BypassIO.
- **PCIe ASPM.** O item 29 não tem fonte externa.
- **Plano Equilibrado.** O item 5 repete a linha 44.

## Em aberto

- O efeito do plano de energia do Atlas num X3D de dois CCDs não foi conferido.
  Mesmo assim, o app volta esse PC para o Equilibrado, como faz com qualquer
  outro plano ([decisão 22](direcao.md#versão-0150)): devolve o padrão onde o
  valor mudado faz mal, ainda que a mudança seja do Atlas, e não mexe nos
  neutros ([decisão 20](direcao.md#versão-0150)).
- Não foram pesquisados: Widgets, Edge em segundo plano, programas de
  inicialização, economia de energia da placa Wi-Fi, energia ociosa do NVMe,
  política de DSCP e a tarefa "Otimizar unidades".

## Páginas que não abriram

Nada delas entrou como número.

- **Recusaram o acesso (403):** TechSpot (XMP e SMT), TechPowerUp (SMT e
  7950X3D), PC Games Hardware, The FPS Review, Igor's Lab, LTT Labs e o blog
  maxofs2d.
- **Só o título ou a navegação:** Tom's Hardware (NVMe nativo, BitLocker,
  I226-V, um DIMM), TechRadar (Gaming Copilot) e o suporte do Xbox (Modo de
  Jogo).
- **Outras falhas:** AnandTech sobre a I226-V (redireciona para o fórum); artigo
  SyncScan da UCSD (sem resposta); duas páginas da Microsoft com 404.

A análise da PC Gamer sobre um pente só, que não tinha carregado na pesquisa,
abriu na conferência de 16/12.

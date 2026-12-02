<p align="center"><img src="assets/logo.svg" alt="Logo do nv-tuner" width="96" height="96"></p>

# nv-tuner

Ajuste automático do perfil do driver NVIDIA no Windows, global e por jogo,
a partir de regras declarativas sobre a sua GPU, os jogos instalados e as
suas preferências.

> **Aviso:** o nv-tuner altera o perfil do driver NVIDIA (DRS). Antes de mudar
> cada ajuste ele guarda o valor original, e **Desfazer tudo** volta todos eles.

## Status

**Pré-alfa.** Testado em pouquíssimas máquinas (uma GPU Turing, um
driver). Espere bugs. O MSI **não é assinado** digitalmente; os lançamentos
são assinados com Minisign.

## O que faz

- Detecta a GPU e os jogos instalados (Steam, Epic, GOG, Riot, Ubisoft, EA,
  Battle.net, Xbox e o que estiver em "Aplicativos instalados").
- Avalia as regras de [`regras/`](regras/) e grava no driver só o que estiver
  diferente, conferindo depois de gravar. Só regras **estáveis**, com
  evidência medida, entram.
- Deixa V-Sync e G-SYNC sempre desligados no driver (menor latência).
- Preferências na tela: **perfil** (desempenho máximo, equilibrado ou alta
  fidelidade) e **limite de FPS**. Cada escolha é aplicada na hora.
- Mostra, para os jogos competitivos conhecidos, o que ajustar dentro do jogo.
- A cada logon, uma tarefa agendada roda `nv-tuner --aplicar` e recoloca os
  ajustes (por exemplo, depois de um driver novo). **O plano do app sempre
  vence:** um ajuste mudado no Painel NVIDIA volta no próximo logon. Para
  outro resultado, mude a preferência no app ou use **Desfazer tudo**.
- Com um jogo ou anticheat aberto, não grava nada no driver.
- Ao abrir, confere se há versão nova; **Atualizar** baixa o MSI, confere a
  assinatura e o SHA-256 e instala.

O app nunca injeta código, nunca abre processos de jogos ou de anticheats
(vê os jogos abertos só pela lista de processos, por nome) e nunca altera
arquivos dos jogos.

## Instalação

Requisitos: Windows 10 ou 11 de 64 bits, GPU NVIDIA com o driver instalado e
conta de administrador.

1. Baixe `nv-tuner-<versão>-x64.msi` e o `.sha256` em [Releases](../../releases).
2. Confira o SHA256 no PowerShell:

   ```powershell
   (Get-FileHash .\nv-tuner-<versão>-x64.msi -Algorithm SHA256).Hash.ToLower()
   Get-Content .\nv-tuner-<versão>-x64.msi.sha256
   ```

3. Execute o MSI. Como ele não é assinado, o SmartScreen pode mostrar “O
   Windows protegeu o computador”: **Mais informações** → **Executar assim
   mesmo** (só depois de conferir o SHA256).
4. Abra o **nv-tuner** pelo Menu Iniciar. Ele pede administrador ao abrir,
   porque grava no driver.

**Vindo da v0.5 ou anterior** (versões com serviço e agente): use **Desfazer
tudo** na versão antiga e desinstale-a antes. A versão nova não lê o estado antigo,
e ajustes do Windows ou de arquivos de jogo que a versão antiga tenha feito
continuam como estão.

### Desinstalar

Use **Desfazer tudo** antes e depois **Configurações → Aplicativos →
nv-tuner → Desinstalar**. Desinstalar sozinho deixa o perfil do driver como
está. O estado fica em `%ProgramData%\nv-tuner`.

## Como funciona

Um executável só, `nv-tuner.exe`, em um crate:

| Módulo | Papel |
|---|---|
| `nucleo` | Catálogo de settings, regras, preferências e avaliador (puro) |
| `deteccao` | GPU, jogos instalados e fatos de cada jogo (só lê) |
| `motor` | Plano contra o driver, gravação conferida e Desfazer tudo |
| `atualizacao` | Versão nova assinada, conferida ao abrir |
| `app` | Junta tudo; usado pela janela e pelo `--aplicar` |
| `janela` | Interface (GPUI) |

Outros crates do workspace: `nvt-drs` (FFI própria da NVAPI DRS),
`nvt-atualizacao` (verificador do manifesto assinado) e `nvt-assinar`
(assinatura das releases).

O estado é um arquivo só, `%ProgramData%\nv-tuner\nv-tuner.json`:
preferências, ligado ou desligado e o valor original de cada ajuste gravado.

## Como reportar problemas

Abra uma [issue](../../issues) com a versão do nv-tuner, o modelo da GPU, a
versão do driver e do Windows, o que você fez e o que aconteceu. O resultado
do último `--aplicar` fica em `%ProgramData%\nv-tuner\aplicar.log`. **Não
inclua dados pessoais.** Vulnerabilidades vão por [SECURITY.md](SECURITY.md).

## Compilação

Requer Rust stable (toolchain MSVC). O build release da interface precisa do
Windows SDK (`fxc.exe`); o MSI precisa do .NET SDK 8+ (só para rodar o WiX).

```powershell
cargo test --workspace          # não exige GPU NVIDIA nem administrador
powershell -ExecutionPolicy Bypass -File instalador\build-msi.ps1   # MSI em target\dist\
```

Os testes que dependem do driver NVIDIA ou de administrador são `#[ignore]`
(`cargo test -p nvt-drs -- --ignored`).

## Contribuição

Veja [CONTRIBUTING.md](CONTRIBUTING.md).

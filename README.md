<p align="center"><img src="assets/logo.svg" alt="Logo do nv-tuner" width="96" height="96"></p>

# nv-tuner

Pós-configuração NVIDIA para quem joga e nunca troca FPS, frametime ou input
lag por qualidade visual. Ajusta o perfil do driver NVIDIA, global e por
jogo, a partir de regras declarativas medidas, e deixa a tela na taxa de
atualização máxima e com a cor em faixa completa.

> **Aviso:** o nv-tuner altera o perfil do driver NVIDIA (DRS), a taxa de
> atualização e a faixa de cor do monitor principal. Antes de mudar cada
> ajuste ele guarda o valor original, e **Desfazer tudo** volta todos eles.

## Onde ele entra

O fluxo pensado é este:

1. Formatar o PC e atualizar o Windows até a última versão.
2. Instalar o [AtlasOS](https://atlasos.net/).
3. Instalar o driver NVIDIA (o guia do Atlas recomenda o NVCleanstall).
4. Instalar e abrir o **nv-tuner**.

O AtlasOS cuida do Windows (serviços, energia, privacidade, agendamento) e
deixa a parte NVIDIA para o usuário fazer à mão. O nv-tuner faz essa parte
por você, com um critério próprio: cada ajuste do guia do Atlas só entra
depois de medido (veja [`regras/candidatos-atlas.md`](regras/candidatos-atlas.md)).

O nv-tuner **não**:

- mexe em nenhum ajuste do Windows, nem nos que o AtlasOS deixa de fora;
- instala, atualiza ou limpa o driver NVIDIA;
- exige nem detecta o AtlasOS: funciona em qualquer Windows 10 ou 11.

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
- Não há perfil de qualidade: toda regra estável entra, qualquer que seja o
  impacto visual. A única preferência é o **limite de FPS**, aplicado na hora.
- **Tela:** coloca o monitor principal (na GPU NVIDIA) no maior Hz que ele
  anuncia na resolução atual, testando o modo antes, e a saída RGB em faixa
  completa (Full). Em YCbCr, a faixa não muda. Isso vale pela janela; o
  Windows e o driver guardam os dois ajustes.
- Mostra, para os jogos competitivos conhecidos, o que ajustar dentro do jogo.
- A cada logon, uma tarefa agendada roda `nv-tuner --aplicar` e recoloca os
  ajustes do driver (por exemplo, depois de um driver novo). A tela não é
  ajustada pela tarefa, que roda como SYSTEM: abra o app depois de trocar de
  monitor. **O plano do app sempre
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
| `motor` | Plano contra o driver e a tela, gravação conferida e Desfazer tudo |
| `atualizacao` | Versão nova assinada, conferida ao abrir |
| `app` | Junta tudo; usado pela janela e pelo `--aplicar` |
| `janela` | Interface (GPUI) |

Outros crates do workspace: `nvt-drs` (FFI própria da NVAPI DRS),
`nvt-atualizacao` (verificador do manifesto assinado) e `nvt-assinar`
(assinatura das releases).

O estado é um arquivo só, `%ProgramData%\nv-tuner\nv-tuner.json`:
preferências, ligado ou desligado e o valor original de cada ajuste gravado
(driver e tela).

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

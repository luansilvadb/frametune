# Como contribuir

Obrigado pelo interesse! O FrameTune está em pré-alfa: issues, discussões e
pull requests pequenos e focados são bem-vindos.

## Propor uma regra

As regras ficam em [`regras/`](regras/). Antes de propor uma, leia
[`regras/README.md`](regras/README.md) e os arquivos `regras/*.toml`.
Resumo:

1. **Formato.** Siga o formato das regras existentes em `regras/*.toml`
   (os campos estão descritos nos comentários do topo de `regras/jogos.toml` e `regras/settings.toml`); settings novas entram em
   `regras/settings.toml` com ID e valores de fonte verificável (NVAPI
   `NvApiDriverSettings.h` ou NVIDIA Profile Inspector).
2. **Evidência medida.** `motivo` e `evidencia` são obrigatórios. Evidência
   boa é medição (PresentMon, mediana de várias capturas, comparada com a
   variação entre sessões), informando GPU, driver e jogo ou cena, ou fonte
   oficial. A medição automática nos simuladores (veja [Medir](#medir))
   conta como medição: teste U exato com 4 sessões ou mais de cada lado e a
   melhora confirmada em sessões novas (critério em
   [`regras/candidatos-drs.md`](regras/candidatos-drs.md#critério)). Opinião
   ou “dica de fórum” não basta.
3. **Só regra confirmada entra.** O app aplica só regras `estavel`: uma regra
   nova só é aceita com medição em pelo menos uma GPU da arquitetura alvo e
   sem regressão de estabilidade (prioridade: estabilidade > latência > FPS).
   Proposta ainda sem medição fica na issue ou no PR, não em `regras/`.
4. **Impacto visual honesto** e condições explícitas, como descrito no guia.
5. **Sem dados pessoais** em regras, evidências, logs ou capturas: nomes de
   usuário, caminhos da sua máquina, números de série, IDs de hardware.

## Código

Requer Rust stable (MSVC), Windows SDK para a interface e .NET SDK 8+ para o
MSI (`instalador\build-msi.ps1`, saída em `target\dist\`). O DirectX 12 do
simulador Bevy também usa o Windows SDK: os shaders são compilados com o DXC
(`dxcompiler.dll` da versão mais nova em `Windows Kits\10\bin`, ou o caminho
na variável `NVT_DXC`). Sem ele o `nvt-bevy` não roda em DX12; o Vulkan não
precisa.

O app é um executável só, `nv-tuner.exe`:

| Módulo | Papel |
|---|---|
| `nucleo` | Settings, regras, preferências e avaliador |
| `deteccao` | GPU e jogos instalados, só leitura |
| `motor` | Plano, gravação conferida (driver, tela e ajustes do Windows) e Desfazer tudo |
| `atualizacao` | Atualização assinada, conferida ao abrir |
| `app` | Junta tudo para a janela e o `--aplicar` |
| `janela` | Interface em GPUI |

O estado fica em `%ProgramData%\nv-tuner\nv-tuner.json`. Outros crates:

| Crate | Papel |
|---|---|
| `nvt-drs` | NVAPI DRS |
| `nvt-atualizacao` | Verificador do manifesto de atualização |
| `nvt-assinar` | Assinatura das releases |
| `nvt-medir` | Kit de medição: aplica a base, roda os simuladores com o PresentMon e decide (veja [Medir](#medir)) |
| `nvt-sim` | Simulador em Direct3D 11, Direct3D 12 e Vulkan; decide o DX11 |
| `nvt-bevy` | Simulador Bevy, uma cidade procedural em DX12 e Vulkan; decide essas duas APIs. Fica fora do workspace, com `Cargo.lock` e MSRV (1.97.1) próprios |
| `nvt-cena` | Lógica pura da cena dos simuladores, sem Bevy: fases de carga, câmera, texturas, opções e o contrato de saída que o `nvt-medir` lê. Testada no workspace |
| `nvt-ambiente` | Aplica e desfaz as regras do repositório com o motor do app, sem a janela, e confere que o FrameTune instalado está desligado |

Os crates de medição (`nvt-medir`, `nvt-sim`, `nvt-bevy`, `nvt-cena` e
`nvt-ambiente`) não entram no MSI. A biblioteca `nv_tuner` compila sem a
interface: o `nvt-ambiente` a usa sem a feature `janela`, que traz o GPUI.

Antes de abrir o PR, rode (o CI roda o mesmo):

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p nvt-ambiente --all-targets --locked -- -D warnings   # a biblioteca sem a janela
cargo test --workspace --locked
```

O `nvt-bevy` tem job próprio, [`bevy.yml`](.github/workflows/bevy.yml): roda
só quando mudam `crates/nvt-bevy`, `crates/nvt-cena`, o `Cargo.toml` raiz ou o
`rustfmt.toml`, e não é obrigatório na proteção da `main`. Se mexer nesses
caminhos, rode o mesmo localmente, com Rust 1.97.1 ou mais novo:

```powershell
cargo fmt --manifest-path crates/nvt-bevy/Cargo.toml -- --check
cargo clippy --manifest-path crates/nvt-bevy/Cargo.toml --all-targets --locked --target-dir target/nvt-bevy -- -D warnings
cargo test --manifest-path crates/nvt-bevy/Cargo.toml --locked --target-dir target/nvt-bevy
cargo build --manifest-path crates/nvt-bevy/Cargo.toml --locked --target-dir target/nvt-bevy
```

Mudou o `crates/nvt-bevy/Cargo.lock`? Refaça
[`crates/nvt-bevy/LICENCAS.md`](crates/nvt-bevy/LICENCAS.md) com o comando
que está nele: só entram licenças compatíveis com a MIT.

Testes que precisam do driver NVIDIA ou de administrador devem ser
`#[ignore = "motivo"]`: o CI não tem GPU NVIDIA. Nada de gravar no DRS em
testes não ignorados.

Textos voltados ao usuário, documentação e mensagens de commit são em
português do Brasil, com acentuação correta.

## Medir

O `nvt-medir` mede candidatos a regra nos simuladores e decide pelo critério
de [`regras/candidatos-drs.md`](regras/candidatos-drs.md#critério); a política
está em [`regras/README.md`](regras/README.md#medição). Antes de medir:

- terminal de **administrador** na raiz do repositório (gravar no driver e no
  registro exige);
- o PresentMon (`PresentMon-*.exe`) em `local/presentmon/`;
- o FrameTune instalado **desligado** (Desfazer tudo) e **fechado**: a base
  são as regras de `regras/`, aplicadas pelo próprio medidor, que recusa
  medir com o app ligado;
- o PC sem uso durante a execução (perder o primeiro plano recusa a sessão)
  e o monitor no Hz máximo.

```powershell
cargo run --release -p nvt-medir -- estado                               # tem de dizer "nada aplicado"
cargo run --release -p nvt-medir -- checar <candidato> --sim bevy        # sessão curta: o ajuste pegou? a trava passa?
cargo run --release -p nvt-medir -- auto <candidato> --sim bevy --plano  # agenda e tempo, sem medir
cargo run --release -p nvt-medir -- auto <candidato> --sim bevy          # DX12 e Vulkan no nvt-bevy
cargo run --release -p nvt-medir -- auto <candidato> --apis dx11         # DX11 no nvt-sim
cargo run --release -p nvt-medir -- decidir <execução bevy>:dx12,vulkan <execução nvt-sim>:dx11
```

O `auto` nunca grava em `regras/`: deixa a proposta na pasta da execução, em
`local/medicao/` (fora do git). O `decidir` junta as execuções e mostra a
decisão; com `--aplicar` e `regras/` limpo no git, grava o que passou em
`regras/base.toml` (e em `regras/settings.toml`, se a setting for nova), com
a evidência.

Se algo falhar ou a execução for interrompida, volte tudo ao original e
confira:

```powershell
cargo run --release -p nvt-medir -- voltar   # candidato, regras e preparo, comparando com o retrato de antes
cargo run --release -p nvt-medir -- estado
```

## Chave de assinatura

A atualização automática só instala o que foi assinado com a chave Minisign do
projeto. A chave pública fica no
repositório, em [`instalador/frametune-minisign.pub`](instalador/frametune-minisign.pub),
e é embutida nos binários por `include_str!`; a secreta fica só no secret
`NV_TUNER_MINISIGN_KEY` do Environment `release` e em backup offline.

> **Estado atual:** a chave oficial já foi gerada (ID `8F707ABC3095F8DE`) e está em
> `instalador/frametune-minisign.pub`; o Environment `release` e o secret
> `NV_TUNER_MINISIGN_KEY` já existem, e a v0.1.0 foi publicada assinada com ela.
> Os passos abaixo ficam como referência para recuperação (perda da chave) e
> rotação.

### Gerar a chave (uma vez, máquina confiável, de preferência offline)

```powershell
# Fora do repositório; a ferramenta não sobrescreve arquivos existentes.
cargo run -p nvt-assinar -- gerar-chave --publica C:\chave\nv-tuner-minisign.pub --secreta C:\chave\nv-tuner-minisign.key
```

A chave é gerada **sem senha** (o workflow assina sem interação). Por uma falha
do crate `minisign` 0.7.9 no modo sem senha, a ferramenta usa
`generate_encrypted_keypair(Some(""))`; o resultado equivale a `minisign -G -W`.

### Gravar o secret (só a linha base64, sem imprimir a chave)

O `.key` tem duas linhas; o GitHub mascara os logs **por linha**, e a primeira
(“untrusted comment: …”) é texto comum. Grave **só a segunda linha** (base64): o
`nvt-assinar assinar` aceita essa linha e remonta a chave.

```powershell
# GitHub CLI autenticado como mantenedor; a linha vai pelo pipe, sem eco no terminal.
(Get-Content C:\chave\nv-tuner-minisign.key)[1] | gh secret set NV_TUNER_MINISIGN_KEY --env release --repo luansilvadb/frametune
gh secret list --env release --repo luansilvadb/frametune   # mostra só nome e data
```

**Não** crie o secret no nível do repositório: só o job ligado ao Environment
`release` pode lê-lo.

### Environment, ruleset de tags e proteção da `main` (Q10)

1. **Environment `release`**: *Settings → Environments → New environment* →
   `release`; em *Deployment branches and tags*, escolha *Selected branches and
   tags* e adicione só a regra de **tag** `v*`. Recomendado: marcar **Required
   reviewers** com o próprio mantenedor, para cada lançamento esperar a aprovação
   dele antes de o job `msi` (o único que lê o secret) começar. **Decisão do
   mantenedor (2026-11-26):** o Environment foi criado **sem** revisores
   obrigatórios, por praticidade, com a regra de tag `v*` e o secret só nele.
   Risco residual: quem puder criar uma tag `v*` num commit da `main` com CI
   verde publica uma release assinada sem aprovação; o que protege é a conta do
   mantenedor, a proteção da `main` e o ruleset de tags (itens 2 e 3, que
   continuam recomendados). Pela CLI (revisores, se adotados, pela interface):

   ```powershell
   gh api -X PUT repos/luansilvadb/frametune/environments/release -F "deployment_branch_policy[protected_branches]=false" -F "deployment_branch_policy[custom_branch_policies]=true"
   gh api -X POST repos/luansilvadb/frametune/environments/release/deployment-branch-policies -f name="v*" -f type=tag
   ```

2. **Ruleset de tags**: *Settings → Rules → Rulesets → New tag ruleset*, alvo
   `v*`, com *Restrict creations*, *Restrict updates* e *Restrict deletions* e só
   o mantenedor na lista de *bypass*. Quem cria uma tag `v*` dispara a assinatura
   do que estiver naquele commit.
3. **Proteção da `main`**: *Settings → Rules → Rulesets → New branch ruleset*,
   alvo `main`, exigindo pull request e o status do workflow `CI` e bloqueando
   *force push* e exclusão. O release só publica commit que está na `main` com CI
   verde.

Por que os três juntos: o `release.yml` já roda num job **sem secret**
(`verificar`) a exigência de que o commit da tag seja ancestral da `origin/main` e
tenha CI de push verde, e só então o job `msi` (Environment `release`) compila e
assina aquele SHA exato. Isso impede que uma tag sobre um commit não revisado
chegue à chave. O que sobra é quem consegue pôr código na `main` ou empurrar uma
tag `v*` (conta comprometida, token vazado): a proteção da `main` obriga PR com
CI, o ruleset de tags restringe quem cria `v*`, e os revisores obrigatórios do
Environment (recomendados; hoje desligados por decisão do mantenedor, item 1)
fariam o mantenedor aprovar cada lançamento antes de o secret ser
entregue. Sem eles, o workflow sozinho não fecha esse risco.

### Publicar a chave pública

```powershell
Copy-Item C:\chave\nv-tuner-minisign.pub instalador\frametune-minisign.pub
cargo test -p nvt-atualizacao   # a chave decodifica e não é a de teste
git add instalador/frametune-minisign.pub
git commit -m "Chave pública oficial de atualização"
```

A primeira versão lançada com essa chave é a primeira que aceita atualizações;
quem tem versão anterior instala essa à mão uma vez (bootstrap).

### Backup e perda

- Guarde `nv-tuner-minisign.key` em **dois meios offline** (ex.: pendrive
  cifrado + cofre de senhas) e apague a cópia da máquina de trabalho.
- **Sem a chave, nenhuma máquina instalada aceita atualizações.** Perdida a
  chave, é preciso gerar outra, publicar uma versão com a pública nova e
  **reinstalar à mão em todas as máquinas**: não há caminho automático.
- Vazamento: faça a rotação abaixo o quanto antes; não há revogação online.

### Rotação

1. Gere a chave nova offline (`gerar-chave` em outra pasta) e faça backup.
2. Publique a versão **N** assinada pela chave **antiga** (secret ainda antigo),
   com a pública **nova** em `instalador/frametune-minisign.pub`.
3. Com N já Latest, troque o secret pela linha base64 da chave nova; de N+1 em
   diante o workflow assina com ela.
4. Máquinas que pularem N continuam aceitando só a antiga: N é intermediária
   obrigatória enquanto houver máquinas antigas. Se a chave antiga vazou, essas
   máquinas precisam de reinstalação manual.

### Verificação manual (usuários)

Cada release traz `nv-tuner-X.Y.Z-x64.msi.minisig` e `atualizacao.json.minisig`.
Com o [minisign](https://jedisct1.github.io/minisign/) oficial e o
`instalador/frametune-minisign.pub` do repositório:

```powershell
minisign -Vm nv-tuner-X.Y.Z-x64.msi -p frametune-minisign.pub
minisign -Vm atualizacao.json -p frametune-minisign.pub
```

O comentário confiável exibido deve ser `nv-tuner msi versao=X.Y.Z sha256=<hash>`
(e `nv-tuner atualizacao formato=1 versao=X.Y.Z` para o manifesto). Com o
repositório, `cargo run -p nvt-assinar -- verificar --dir <pasta com os cinco
arquivos>` usa o mesmo verificador do app.

## Como lançar uma versão

A release é criada pelo workflow [`release.yml`](.github/workflows/release.yml)
quando uma tag `vX.Y.Z` chega ao GitHub. Primeiro o job `verificar`, **sem**
acesso ao secret, exige que o commit da tag seja ancestral de (ou igual a)
`origin/main` e que o CI de push desse mesmo SHA na `main` tenha terminado com
sucesso (espera até 30 min), e confere tag × `Cargo.toml`, versão **maior** que a
Latest atual, a feature `laboratorio` desligada e que a chave embutida **não** é a
provisória. Só então o job `msi` roda no Environment `release` (após a aprovação
do revisor, se houver revisores obrigatórios), faz checkout do SHA exato verificado (e confere que a tag ainda
aponta para ele) e, em ordem: confere a presença do secret; compila em release
(`--locked`, sem cache); gera o MSI e o
`.sha256`; roda `nvt-assinar assinar --versao X.Y.Z --msi <msi>` (gera
`atualizacao.json`, `atualizacao.json.minisig` e `<msi>.minisig`); cria a release
em **rascunho** com os cinco arquivos; baixa os cinco para uma pasta limpa e roda
`nvt-assinar verificar --dir`; anexa uma cópia idêntica do MSI com o nome
`FrameTune-X.Y.Z-x64.msi`, para quem baixa pela página (o updater usa só o
`nv-tuner-X.Y.Z-x64.msi`); espera o workflow `CI` do mesmo commit **na `main`**
terminar com sucesso; e só então publica como **normal e Latest**. As notas saem
de [`.github/release-notes-template.md`](.github/release-notes-template.md) + a
seção da versão no [`CHANGELOG.md`](CHANGELOG.md), via
[`.github/scripts/notas-release.ps1`](.github/scripts/notas-release.ps1). Cada máquina vê a versão nova na
próxima vez que o app for aberto.

1. **CHANGELOG.** Renomeie `## [Não lançado]` para `## [X.Y.Z] - AAAA-MM-DD`,
   crie um `## [Não lançado]` vazio acima e atualize os links do rodapé.
   - O título da release é só `FrameTune vX.Y.Z`, sem resumo.
   - Um item por linha (sem quebrar o texto): o GitHub mostra cada quebra de
     linha das notas como quebra de verdade.
   - Redação (vale também para commits):
     - Item com uma frase de até 15 palavras.
       Assunto de commit com até 50 caracteres.
     - Diga o que mudou, não o porquê nem o como.
     - Sem números de medição nem links para eles. O detalhe fica em `regras/`.
     - Sem negrito, rótulo com dois-pontos, parênteses explicativos,
       ponto-e-vírgula ou listas longas.
     - Sem subtítulos: uma lista só por versão, cada item claro sozinho.
   - Sem imagens.
   - Sem a seção `## [X.Y.Z]`, o workflow falha antes de criar a release.
2. **Versão.** Suba `version` em `[workspace.package]` do `Cargo.toml` para
   `X.Y.Z` (a tag precisa bater e ser maior que a Latest, senão o workflow
   falha) e rode `cargo build` para atualizar o `Cargo.lock`.
3. **Commit** na `main` (por pull request, com CI verde).
4. **Tag** num commit que já está na `main`: `git tag vX.Y.Z` e
   `git push origin vX.Y.Z`. Tag em commit fora da `main` nunca publica.
5. Acompanhe o workflow em *Actions* e confira a release publicada.

### Se o workflow falhar depois do rascunho

A release fica em **rascunho** (nunca vira Latest, então nenhuma máquina a vê).
Corrija a causa e, antes de reexecutar, apague o rascunho (a tag continua):

```powershell
gh release delete vX.Y.Z --repo luansilvadb/frametune --yes
gh run rerun <id-da-execução> --repo luansilvadb/frametune
```

Se a correção exigir commit novo, apague também a tag
(`gh release delete vX.Y.Z --repo luansilvadb/frametune --cleanup-tag --yes` e
`git tag -d vX.Y.Z`) e crie-a de novo no commit corrigido. Nunca publique um
rascunho à mão: a verificação e a espera do CI são o que garante o que as
máquinas vão instalar.

## Licença

Ao contribuir, você concorda em licenciar sua contribuição sob a
[licença MIT](LICENSE) do projeto.

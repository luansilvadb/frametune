# Como contribuir

O FrameTune está em pré-alfa: issues, discussões e pull requests pequenos e
focados são bem-vindos.

## Propor uma regra

As regras ficam em [`regras/`](regras/). Leia antes o
[`regras/README.md`](regras/README.md) e os arquivos `regras/*.toml`.

1. **Formato.** Siga as regras existentes (os campos estão nos comentários do
   topo de `regras/jogos.toml` e `regras/settings.toml`). Setting nova entra em
   `regras/settings.toml` com ID e valores de fonte verificável (NVAPI
   `NvApiDriverSettings.h` ou NVIDIA Profile Inspector).
2. **Evidência medida.** `motivo` e `evidencia` são obrigatórios: medição
   (PresentMon ou os simuladores, veja [Medir](#medir)) com GPU, driver e jogo
   ou cena. Fonte oficial entra na `evidencia` só junto com a medição, nunca
   no lugar dela. O critério está em
   [`regras/candidatos-drs.md`](regras/candidatos-drs.md#critério). Opinião ou
   “dica de fórum” não basta.
3. **Só regra que passa na régua entra.** O app aplica só regras `estavel`,
   com medição em pelo menos uma GPU da arquitetura alvo e sem regressão de
   estabilidade (estabilidade > latência > FPS), por um de dois caminhos:
   ganho medido e confirmado
   ([critério](regras/candidatos-drs.md#critério)); ou fonte oficial
   (Microsoft, NVIDIA ou o fabricante do hardware) dizendo que o ajuste ajuda
   em jogo, mais medição no simulador com `sem piora: sim`, sem rodada de
   confirmação ([detalhes](regras/candidatos-drs.md#fonte-oficial-e-sem-piora)).
   Documentação que só descreve o ajuste e fonte da comunidade (fóruns, Blur
   Busters, AtlasOS, NVIDIA Profile Inspector, imprensa) não valem como fonte.
   Pelo segundo caminho, a regra é escrita à mão, com a fonte e a medição na
   `evidencia`. Proposta sem medição fica na issue ou no PR.
4. **Impacto visual honesto** e condições explícitas, como descrito no guia.
5. **Sem dados pessoais** em regras, evidências, logs ou capturas.

## Código

Requer Rust stable (MSVC), Windows SDK para a interface e .NET SDK 8+ para o
MSI (`instalador\build-msi.ps1`, saída em `target\dist\`).

O app é um executável só, `nv-tuner.exe`:

| Módulo | Papel |
|---|---|
| `nucleo` | Settings, regras, preferências e avaliador |
| `deteccao` | GPU e jogos instalados, só leitura |
| `motor` | Plano, gravação conferida (driver, tela e ajustes do Windows) e Desfazer tudo |
| `atualizacao` | Atualização assinada, conferida ao abrir |
| `app` | Junta tudo para a janela e o `--aplicar` |
| `janela` | Interface em GPUI |

O estado fica em `%ProgramData%\nv-tuner\nv-tuner.json`. Outros crates que vão
no app ou no lançamento:

| Crate | Papel |
|---|---|
| `nvt-drs` | NVAPI DRS |
| `nvt-atualizacao` | Verificador do manifesto de atualização |
| `nvt-assinar` | Assinatura das releases |

Antes de abrir o PR, rode (o CI roda o mesmo):

```powershell
cargo fmt -p nv-tuner -p nvt-drs -p nvt-atualizacao -p nvt-assinar -- --check
cargo clippy -p nv-tuner -p nvt-drs -p nvt-atualizacao -p nvt-assinar --all-targets --locked -- -D warnings
cargo test -p nv-tuner -p nvt-drs -p nvt-atualizacao -p nvt-assinar --locked
```

Os testes cobrem só o que protege o PC de quem usa: gravação no driver, na
tela e no Windows (com a lista permitida), Desfazer tudo, a trava de jogo ou
anticheat aberto, atualização assinada e a carga das regras e das tabelas de
detecção embutidas. Teste novo só se proteger uma dessas coisas.
Teste que precisa do driver NVIDIA ou de administrador é
`#[ignore = "motivo"]`: o CI não tem GPU NVIDIA, e nada grava no DRS em teste
não ignorado.

Textos voltados ao usuário, documentação e mensagens de commit são em
português do Brasil, com acentuação correta.

### Laboratório

Os crates de medição não entram no MSI nem no CI. Rode os comandos desta
seção quando mexer neles e também quando mudar a API do `nv-tuner` ou do
`nvt-drs`: o laboratório usa os dois, e o CI não acusa a quebra.

| Crate | Papel |
|---|---|
| `nvt-medir` | Kit de medição: aplica a base, roda os simuladores com o PresentMon e decide (veja [Medir](#medir)) |
| `nvt-sim` | Simulador em Direct3D 11, Direct3D 12 e Vulkan; decide o DX11 |
| `nvt-bevy` | Simulador Bevy, uma cidade procedural em DX12 e Vulkan; decide essas duas APIs. Fica fora do workspace, com `Cargo.lock` e MSRV (1.97.1) próprios |
| `nvt-cena` | Lógica pura da cena dos simuladores, sem Bevy: fases de carga, câmera, texturas, opções e o contrato de saída que o `nvt-medir` lê |
| `nvt-ambiente` | Aplica e desfaz as regras do repositório com o motor do app, sem a janela (usa a biblioteca `nv_tuner` sem a feature `janela`), e confere que o FrameTune instalado está desligado |

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p nvt-ambiente --all-targets --locked -- -D warnings   # a biblioteca sem a janela
cargo test --workspace --locked
```

O `nvt-bevy` tem workflow próprio, [`bevy.yml`](.github/workflows/bevy.yml),
que só roda à mão (`gh workflow run bevy.yml --ref <branch>`). Localmente, com
Rust 1.97.1 ou mais novo:

```powershell
cargo fmt --manifest-path crates/nvt-bevy/Cargo.toml -- --check
cargo clippy --manifest-path crates/nvt-bevy/Cargo.toml --all-targets --locked --target-dir target/nvt-bevy -- -D warnings
cargo test --manifest-path crates/nvt-bevy/Cargo.toml --locked --target-dir target/nvt-bevy
cargo build --manifest-path crates/nvt-bevy/Cargo.toml --locked --target-dir target/nvt-bevy
```

O DirectX 12 do `nvt-bevy` compila os shaders com o DXC do Windows SDK
(`dxcompiler.dll` da versão mais nova em `Windows Kits\10\bin`, ou o caminho
na variável `NVT_DXC`); o Vulkan não precisa. Mudou o
`crates/nvt-bevy/Cargo.lock`? Refaça
[`crates/nvt-bevy/LICENCAS.md`](crates/nvt-bevy/LICENCAS.md) com o comando
que está nele: só entram licenças compatíveis com a MIT.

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

O `decidir` também imprime, logo abaixo da decisão de cada candidato, a linha
`sem piora: sim`, `sem piora: não (…)` ou `sem piora: indeterminado (…)`, pela
regra de piora do critério e sem rodada de confirmação, e guarda o veredito em
`decisoes-conjuntas.json`. Ele não muda a decisão nem o que o `--aplicar`
grava, e o `indeterminado` aparece quando faltam sessões ou APIs medidas.

VBS, HVCI, mitigações de CPU e HAGS só valem depois de reiniciar o PC. Num
terminal de administrador, com a conta que entra no Windows:

```powershell
cargo run --release -p nvt-medir -- reinicio plano                           # só lê: o que dá para medir, boots e tempo
cargo run --release -p nvt-medir -- reinicio iniciar <candidato> --sozinho   # um comando só: reinicia e mede até o fim
cargo run --release -p nvt-medir -- reinicio confirmar <campanha> --sozinho  # o original foi melhor que o candidato: isso se repete?
```

O `confirmar` recebe o nome da pasta da campanha em `local\medicao\reinicio\` e
repete a comparação dela em boots novos (o critério está em
[`candidatos-drs.md`](regras/candidatos-drs.md#com-reinício)).

O `plano` mostra, de cada candidato, o que impede a medição neste PC (`FORA:`,
inclusive o que a trava de anticheat bloqueia) e o que a trava só avisa
(`AVISO:`). Ela bloqueia só a proteção que uma fonte oficial diz ser exigida
por um anticheat instalado, e também bloqueia, se a varredura falhar, todo
candidato que desliga proteção. O `iniciar` e o `confirmar` repetem os avisos
antes de gravar qualquer coisa (com `--sozinho`, antes da contagem de 30 s do
primeiro reinício). No fim, o relatório da campanha traz `sem piora: sim`,
`não (…)` ou `indeterminado (…)` de cada candidato, e o `campanha.json` guarda
o veredito.

Antes, pause o Windows Update, salve tudo e feche os programas; até o fim,
não mexa no repositório.

Com `--sozinho`, a campanha reinicia o PC e continua a cada logon até o fim, e
deixa o relatório aberto na tela. Você só entra no Windows (senha ou PIN, se
ele pedir) em até 15 minutos e não usa o PC: o kit não guarda senha nem liga
login automático.

- **Parar:** Ctrl+C na janela da campanha (há 30 s de contagem antes de cada
  reinício) ou `nvt-medir voltar` em outro terminal de administrador.
- **Se algo falhar ou mudar fora do kit** (queda de energia, Windows Update,
  driver, registro, reinício que ele não pediu ou que demorou mais de 5 min),
  ela para, devolve o registro e não reinicia mais. Falta você reiniciar para o
  original valer.
- **A tarefa de logon** `nvt-medir-reinicio` existe só durante a campanha. A
  esquecida sai no logon seguinte ou vence em 7 dias.

**Risco aceito: administrador sem o Windows perguntar.** A tarefa roda o kit
elevado a cada logon, sem o aviso do UAC. Enquanto ela existir (1 a 2 h com um
candidato, até 7 dias se a campanha for abandonada), um programa malicioso que
já rode na sua conta, ou em outra que grave na pasta do repositório, pode virar
administrador: basta trocar algo que o kit usa e esperar o reinício, ou
disparar a tarefa antes. O kit não protege nada disto:

- **`target\`:** o `nvt-medir.exe` e os simuladores `nvt-sim.exe` e
  `nvt-bevy.exe`.
- **A compilação:** a cada boot medido, o kit roda `cargo build` elevado. Ele
  usa o Rust e as dependências de `%USERPROFILE%`, executa os `build.rs` e as
  macros delas e do repositório, e obedece a todo `.cargo\config.toml`: o do
  repositório, os das pastas acima e o da sua conta.
- **`cargo` e `git` chamados só pelo nome:** um `cargo.exe` ou `git.exe` ao
  lado do `nvt-medir.exe` roda no lugar do verdadeiro. O `git` também obedece
  ao `.git\config` e ao `%USERPROFILE%\.gitconfig`, que podem mandar rodar
  outro programa.
- **As variáveis de ambiente da sua conta:** a tarefa elevada as herda. O `PATH`
  diz onde achar o `cargo` e o `git`, o `RUSTC_WRAPPER` põe outro programa no
  lugar do compilador e o `CARGO_HOME` aponta para outra pasta do `cargo`.
- **`local\presentmon\`:** o `PresentMon-*.exe`, sem conferir a assinatura.
- **`local\medicao\`:** o `reinicio\estado.json` e os outros arquivos de
  estado dizem o que a volta grava no registro e no driver, sem uma lista do
  que é permitido.
- **`tarefa.xml`:** fica em `local\medicao\reinicio\` entre o kit gravar e o
  Agendador ler. Trocado nesse instante, a tarefa criada é outra.

Por isso, use `--sozinho` só num PC de desenvolvimento, sem programa em que
você não confie, e não deixe a campanha parada no meio: `nvt-medir voltar` tira
a tarefa.

Sem `--sozinho`, nada reinicia sozinho: o `iniciar` grava o primeiro lado, e
depois de cada reinício você roda o `continuar`.

Se algo falhar ou a execução for interrompida, volte tudo ao original e
confira:

```powershell
cargo run --release -p nvt-medir -- voltar   # candidato, regras e preparo, comparando com o retrato de antes
cargo run --release -p nvt-medir -- estado
```

Numa campanha com reinício, o original só volta a valer no boot seguinte: rode
o `voltar`, reinicie e rode o `voltar` de novo para conferir. Se o kit não
rodar, importe o `voltar.reg` da pasta da campanha
(`local/medicao/reinicio/<carimbo>/`; serve no modo de segurança) e reinicie.

## Chave de assinatura

A atualização automática só instala o que foi assinado com a chave Minisign do
projeto. A pública fica em
[`instalador/frametune-minisign.pub`](instalador/frametune-minisign.pub) e é
embutida nos binários por `include_str!`; a secreta fica só no secret
`NV_TUNER_MINISIGN_KEY` do Environment `release` e em backup offline.

A chave oficial (ID `8F707ABC3095F8DE`), o Environment e o secret já existem.
Os passos abaixo servem para recuperação (perda da chave) e rotação.

### Gerar a chave (uma vez, máquina confiável, de preferência offline)

```powershell
# Fora do repositório; a ferramenta não sobrescreve arquivos existentes.
cargo run -p nvt-assinar -- gerar-chave --publica C:\chave\nv-tuner-minisign.pub --secreta C:\chave\nv-tuner-minisign.key
```

A chave é gerada **sem senha** (o workflow assina sem interação); equivale a
`minisign -G -W`.

### Gravar o secret

O `.key` tem duas linhas e o GitHub mascara os logs **por linha**. Grave **só a
segunda linha** (base64): o `nvt-assinar assinar` aceita essa linha e remonta a
chave.

```powershell
# GitHub CLI autenticado como mantenedor; a linha vai pelo pipe, sem eco no terminal.
(Get-Content C:\chave\nv-tuner-minisign.key)[1] | gh secret set NV_TUNER_MINISIGN_KEY --env release --repo luansilvadb/frametune
gh secret list --env release --repo luansilvadb/frametune   # mostra só nome e data
```

**Não** crie o secret no nível do repositório: só o job ligado ao Environment
`release` pode lê-lo.

### Environment, ruleset de tags e proteção da `main`

O `release.yml` só entrega o secret depois de conferir, num job sem secret,
que o commit da tag está na `main` com CI verde. O que sobra é quem consegue
pôr código na `main` ou criar uma tag `v*`. Três configurações fecham isso:

1. **Environment `release`**: *Settings → Environments*, com *Selected branches
   and tags* e só a regra de **tag** `v*`. Hoje está **sem** revisores
   obrigatórios (decisão do mantenedor, 2026-11-26); com eles, cada lançamento
   esperaria a aprovação antes de o job `msi` ler o secret. Risco que fica:
   quem puder criar uma tag `v*` num commit da `main` com CI verde publica uma
   release assinada sem aprovação; o workflow sozinho não fecha isso, o que
   protege é a conta do mantenedor e os itens 2 e 3. Pela CLI:

   ```powershell
   gh api -X PUT repos/luansilvadb/frametune/environments/release -F "deployment_branch_policy[protected_branches]=false" -F "deployment_branch_policy[custom_branch_policies]=true"
   gh api -X POST repos/luansilvadb/frametune/environments/release/deployment-branch-policies -f name="v*" -f type=tag
   ```

2. **Ruleset de tags**: *Settings → Rules → Rulesets → New tag ruleset*, alvo
   `v*`, com *Restrict creations*, *Restrict updates* e *Restrict deletions* e
   só o mantenedor na lista de *bypass*.
3. **Proteção da `main`**: *New branch ruleset*, alvo `main`, exigindo pull
   request e o status do workflow `CI` e bloqueando *force push* e exclusão.

### Publicar a chave pública

```powershell
Copy-Item C:\chave\nv-tuner-minisign.pub instalador\frametune-minisign.pub
cargo test -p nvt-atualizacao   # a chave decodifica e não é a de teste
git add instalador/frametune-minisign.pub
git commit -m "Chave pública oficial de atualização"
```

A primeira versão lançada com essa chave é a primeira que aceita atualizações;
quem tem versão anterior instala essa à mão uma vez.

### Backup e perda

- Guarde `nv-tuner-minisign.key` em **dois meios offline** (ex.: pendrive
  cifrado + cofre de senhas) e apague a cópia da máquina de trabalho.
- **Sem a chave, nenhuma máquina instalada aceita atualizações.** Perdida a
  chave, é preciso gerar outra, publicar uma versão com a pública nova e
  **reinstalar à mão em todas as máquinas**.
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

O workflow [`release.yml`](.github/workflows/release.yml) cria a release quando
uma tag `vX.Y.Z` chega ao GitHub:

- o job `verificar`, **sem** o secret, exige que o commit da tag esteja na
  `main` com o `CI` de push verde (espera até 30 min), que a tag bata com o
  `Cargo.toml` e seja **maior** que a Latest, a feature `laboratorio` desligada
  e que a chave embutida **não** é a provisória;
- o job `msi`, no Environment `release`, compila esse SHA exato, gera e assina
  o MSI, cria a release em **rascunho**, baixa os arquivos e roda
  `nvt-assinar verificar --dir`, anexa uma cópia do MSI com o nome
  `FrameTune-X.Y.Z-x64.msi` (para quem baixa pela página) e só então publica
  como **normal e Latest**.

As notas saem de
[`.github/release-notes-template.md`](.github/release-notes-template.md) + a
seção da versão no [`CHANGELOG.md`](CHANGELOG.md). Cada máquina vê a versão
nova na próxima vez que o app for aberto.

1. **CHANGELOG.** Renomeie `## [Não lançado]` para `## [X.Y.Z] - AAAA-MM-DD`,
   crie um `## [Não lançado]` vazio acima e atualize os links do rodapé. Sem a
   seção `## [X.Y.Z]`, o workflow falha antes de criar a release.
2. **Versão.** Suba `version` em `[workspace.package]` do `Cargo.toml` para
   `X.Y.Z` e rode `cargo build` para atualizar o `Cargo.lock`.
3. **Commit** na `main` (por pull request, com CI verde).
4. **Tag** num commit que já está na `main`: `git tag vX.Y.Z` e
   `git push origin vX.Y.Z`. Tag em commit fora da `main` nunca publica.
5. Acompanhe o workflow em *Actions* e confira a release publicada.

Redação do CHANGELOG (vale também para commits):

- Um item por linha, uma frase de até 15 palavras. Assunto de commit com até
  50 caracteres.
- Diga o que mudou, não o porquê nem o como.
- Sem números de medição nem links para eles: o detalhe fica em `regras/`.
- Sem negrito, rótulo com dois-pontos, parênteses explicativos,
  ponto-e-vírgula, listas longas, subtítulos ou imagens.
- O título da release é só `FrameTune vX.Y.Z`.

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

# Como contribuir

O FrameTune está em pré-alfa: issues, discussões e pull requests pequenos e
focados são bem-vindos.

## Propor uma regra

Leia antes a [direção do produto](regras/direcao.md), o
[`regras/README.md`](regras/README.md) e os arquivos `regras/*.toml`. As regras
ficam em [`regras/`](regras/).

1. **Ambiente, não jogo.** Vale ajuste do driver ou do Windows. Nada que mexa
   na configuração de um jogo.
2. **Formato.** Siga as regras existentes (os campos estão nos comentários do
   topo de `regras/jogos.toml` e `regras/settings.toml`). Setting nova entra em
   `regras/settings.toml` com ID e valores de fonte verificável (NVAPI
   `NvApiDriverSettings.h` ou NVIDIA Profile Inspector).
3. **Régua.** A regra só entra se cumprir os quatro pontos
   ([detalhes](regras/README.md#régua)):
   - efeito comprovado no Windows 11 ou no driver atual;
   - benefício com pelo menos 2 fontes técnicas sérias e independentes;
   - nenhuma piora medida e conhecida em hardware atual;
   - volta com o Desfazer e respeita o que o anticheat exige.

   Fórum, Reddit e listas de otimizadores só servem de pista. Devolver o padrão
   do fabricante não precisa provar benefício. Valem também o
   [equilíbrio](regras/README.md#equilíbrio) e a
   [imagem](regras/README.md#imagem). Não é preciso medir nada. Proposta que
   não passa na régua fica na issue ou no PR.
4. **Evidência.** `motivo` e `evidencia` são obrigatórios. A `evidencia` traz
   as fontes, com links e números. Opinião ou “dica de fórum” não basta.
5. **Impacto visual honesto** e condições explícitas, como descrito no guia.
6. **Sem dados pessoais** em regras, evidências, logs ou capturas.

## Código

Requer Rust stable (MSVC), Windows SDK para a interface e .NET SDK 8+ para o
MSI (`instalador\build-msi.ps1`, saída em `target\dist\`).

O app é um executável só, `nv-tuner.exe`:

| Módulo | Papel |
|---|---|
| `nucleo` | Settings, regras, preferências e avaliador |
| `deteccao` | GPU e jogos instalados, só leitura |
| `motor` | Plano, gravação conferida (driver, tela e ajustes do Windows) e Desfazer tudo |
| `atualizacao` | Atualização conferida por tamanho e SHA-256, ao abrir |
| `app` | Junta tudo para a janela e o `--aplicar` |
| `janela` | Interface em GPUI |

O estado fica em `%ProgramData%\nv-tuner\nv-tuner.json`. Outros crates que vão
no app ou no lançamento:

| Crate | Papel |
|---|---|
| `nvt-drs` | NVAPI DRS |
| `nvt-atualizacao` | Leitor do manifesto de atualização |

Antes do commit, rode:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Os testes cobrem só o que protege o PC de quem usa: gravação no driver, na
tela e no Windows (com a lista permitida), Desfazer tudo, a trava de jogo ou
anticheat aberto, conferência da atualização e a carga das regras e das tabelas
de detecção embutidas. Teste novo só se proteger uma dessas coisas.
Teste que precisa do driver NVIDIA ou de administrador é
`#[ignore = "motivo"]`, porque lê ou grava no PC de quem roda. Nada grava no
DRS em teste não ignorado.

Textos voltados ao usuário, documentação e mensagens de commit são em
português do Brasil, com acentuação correta.

## Como lançar uma versão

A versão é publicada do PC do dono, com um comando. O PC precisa de:

- Rust stable (MSVC);
- .NET SDK 8+;
- `gh` conectado, com permissão de gravar no repositório.

1. **CHANGELOG.** Renomeie `## [Não lançado]` para `## [X.Y.Z] - AAAA-MM-DD`,
   crie um `## [Não lançado]` vazio acima e atualize os links do rodapé.
2. **Versão.** Suba `version` em `[workspace.package]` do `Cargo.toml` para
   `X.Y.Z` e rode `cargo build` para atualizar o `Cargo.lock`.
3. **Commit** na `main` e `git push`.
4. **Publicação.** Rode `instalador\publicar.ps1`. Para ensaiar antes, rode com
   `-SemPublicar`, que faz tudo menos publicar.

O script confere o repositório, a versão e o CHANGELOG, roda os testes, gera o
MSI e o `atualizacao.json` e publica a release como Latest. Cada máquina vê a
versão nova na próxima vez que o app for aberto.

Redação do CHANGELOG (vale também para commits):

- Um item por linha, uma frase de até 15 palavras. Assunto de commit com até
  50 caracteres.
- Diga o que mudou, não o porquê nem o como.
- Sem números de medição nem links para eles: o detalhe fica em `regras/`.
- Sem negrito, rótulo com dois-pontos, parênteses explicativos,
  ponto-e-vírgula, listas longas, subtítulos ou imagens.
- O título da release é só `FrameTune vX.Y.Z`.

### Se o script falhar depois do rascunho

Nenhum PC vê o rascunho. Apague-o e rode o script de novo:

```powershell
gh release delete vX.Y.Z --yes
instalador\publicar.ps1
```

## Licença

Ao contribuir, você concorda em licenciar sua contribuição sob a
[licença MIT](LICENSE) do projeto.

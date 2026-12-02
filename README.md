<p align="center"><img src="assets/logo.svg" alt="Logo do nv-tuner" width="96" height="96"></p>

# nv-tuner

Ajusta o driver NVIDIA, global e por jogo, para menor input lag e frametime estável.
Feito para rodar depois do [AtlasOS](https://atlasos.net/), sem exigi-lo.

Pré-alfa, testado em poucas máquinas. Desfazer tudo volta cada ajuste ao valor original.

## O que faz

- Aplica no driver só regras com ganho medido.
- Deixa V-Sync e G-SYNC desligados.
- Põe o monitor principal no maior Hz e em RGB completo.
- Mostra o que ajustar dentro dos jogos competitivos.
- Reaplica os ajustes a cada logon.
- Não grava nada com jogo ou anticheat aberto.
- Confere atualizações ao abrir.

Não mexe no Windows, não instala o driver e não altera arquivos de jogo.

## Instalação

Windows 10/11 x64, GPU NVIDIA e conta de administrador.

1. Baixe o MSI em [Releases](../../releases).
2. Execute. O MSI não é assinado, então clique em Mais informações e Executar assim mesmo se o Windows bloquear.
3. Abra o nv-tuner pelo Menu Iniciar.

Use Desfazer tudo antes de desinstalar. Quem vem da v0.5 ou anterior deve fazer isso na versão antiga.

## Problemas

Abra uma [issue](../../issues) com a versão do app, GPU, driver e Windows.
O log fica em `%ProgramData%\nv-tuner\aplicar.log`.
Vulnerabilidades vão por [SECURITY.md](SECURITY.md).

## Desenvolvimento

```powershell
cargo test --workspace
```

Arquitetura, regras e lançamento estão no [CONTRIBUTING.md](CONTRIBUTING.md).

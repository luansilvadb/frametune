# Ajustes do Windows

O FrameTune pode gravar ajustes do Windows como grava as settings do
driver: cada um é uma entrada `[[sistema]]` em [`settings.toml`](settings.toml),
numa lista permitida de chaves do registro, e só entra no app como regra
`estavel` com ganho medido. O original vai para o estado antes da gravação, e
o **Desfazer tudo** volta cada ajuste (e apaga as chaves que o app criou).
HKLM a tarefa do logon grava; HKCU só a janela, na sessão do usuário.

Ficam de fora:

- ajustes que exigem reiniciar o PC ou o driver (HAGS, timer resolution
  global, MPO);
- o que o AtlasOS já aplica por padrão (Game Bar e otimizações de tela
  cheia, MMCSS, aceleração do mouse, economia de energia,
  `Win32PrioritySeparation`).

## Candidatos

| Candidato | Ajuste | Cenário do simulador |
|---|---|---|
| `prioridade-alta-jogo` | IFEO `<exe>\PerfOptions\CpuPriorityClass = 3` (prioridade alta) | `jogo` (`nvt-sim-jogo.exe`) |
| `game-mode-off` | HKCU `GameBar\AutoGameModeEnabled = 0` | `livre` (só por pedido) |
| `owg-on` | HKCU `DirectX\UserGpuPreferences`, `SwapEffectUpgradeEnable=1;` | `legado` (só por pedido) |

`nvt-medir checar` confere, antes de medir, se cada ajuste pegou no
simulador: a prioridade do processo, o modo de apresentação e se o Windows
deu recursos de jogo a ele.

## Resultado

Checagem e execução `20261203-211038` (cena 3), RTX 2060 SUPER, driver
621.40, Windows 11 26H2, 1920×1080, 4 sessões de 12 s por lado.

| Candidato | Resultado | Decisão |
|---|---|---|
| `prioridade-alta-jogo` | O processo ficou em prioridade alta. Nenhuma métrica mudou além do ruído em DX11, DX12 e Vulkan. | fora: sem ganho medido |
| `game-mode-off` | O Windows não trata o simulador como jogo (sem recursos de jogo), e o Modo de Jogo não muda nada nele. | não alcançado: fica só por pedido |
| `owg-on` | As otimizações já vêm ligadas neste Windows e não promovem a swap chain antiga do simulador (continua "Composed: Copy with GPU GDI"). | não alcançado: fica só por pedido |

Nenhum ajuste do Windows virou regra. O catálogo mantém só
`prioridade_cpu`, pronto para uma medição futura em jogo de verdade.

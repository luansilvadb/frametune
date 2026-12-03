# Regras

Regras declarativas que o nv-tuner usa para decidir como configurar o perfil
do driver NVIDIA (global e por jogo). Lidas e validadas pelo módulo `nucleo`
do crate `nv-tuner` e embutidas no binário.

| Arquivo | Conteúdo |
|---|---|
| `settings.toml` | Catálogo de settings: nome simbólico → ID DRS e valores aceitos, e os ajustes do Windows (`[[sistema]]`) numa lista permitida de chaves do registro (também é a lista permitida de gravação) |
| `base.toml` | Regras: baseline global, V-Sync e G-SYNC sempre desligados e override de DLSS |
| `jogos.toml` | Base de jogos competitivos: executáveis, anticheat e o que ajustar dentro de cada jogo |
| `candidatos-atlas.md` | Itens do guia do AtlasOS medidos, com o protocolo |
| `candidatos-drs.md` | Settings DRS fora do guia do Atlas, rejulgamento das regras, o simulador e o critério (estabilidade > latência > FPS) |
| `candidatos-sistema.md` | Ajustes do Windows medidos no simulador e os que ficaram de fora |

## Princípios

- Regras são dados, não código: revisáveis em PR e testáveis isoladamente.
- A preferência do usuário (limite de FPS) manda na setting que governa.
- Não há teto de qualidade: `impacto_visual` é informativo e toda regra
  estável entra, qualquer que seja o impacto.
- Toda regra tem motivo e evidência, sem dados pessoais.
- Só regras `estavel`, com evidência medida, entram no app.
- Ajustes do Windows seguem o contrato do driver: original guardado antes,
  Desfazer tudo volta. HKLM a tarefa do logon grava; HKCU só a janela, na
  sessão do usuário. Nada que exija reiniciar nem que o AtlasOS já aplique.

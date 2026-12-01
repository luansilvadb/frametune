# Regras

Regras declarativas que o nv-tuner usa para decidir como configurar o perfil
do driver NVIDIA (global e por jogo). Lidas e validadas pelo crate
`nvt-core` e embutidas no binário.

| Arquivo | Conteúdo |
|---|---|
| `settings.toml` | Catálogo de settings: nome simbólico → ID DRS e valores aceitos (também é a lista permitida do serviço) |
| `base.toml` | Regras base: baseline global, sincronismo conforme a preferência do usuário e override de DLSS |
| `funcionalidades.toml` | Registro do que o app faz, uma entrada por funcionalidade (não é regra); lido por `nvt-service mapa` |

## Princípios

- Regras são dados, não código: revisáveis em PR e testáveis isoladamente.
- Nenhuma regra sobrescreve uma escolha manual do usuário.
- Preferências do usuário (sincronismo, limite de FPS) mandam nas settings
  que governam.
- Toda regra tem motivo e evidência, sem dados pessoais.
- Regra nova começa como `experimental`; só `estavel` entra no plano
  automático.

## Marcar uma funcionalidade como revisada

Em `funcionalidades.toml`, troque `revisado = false` por `revisado = true` na
entrada do ID e recompile. `nvt-service mapa --nao-revisados` lista o que falta;
a marca nunca faz um teste falhar.

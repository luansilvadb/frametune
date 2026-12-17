# Segurança

O FrameTune roda como administrador, grava no perfil do driver NVIDIA e
instala uma tarefa agendada que roda como SYSTEM a cada logon e também depois
da instalação de um driver NVIDIA, então problemas de segurança (escalada de
privilégio pelo diretório `%ProgramData%\nv-tuner`, pela atualização ou pelo
instalador, por exemplo) são levados a sério.

## Como reportar uma vulnerabilidade

**Não abra issue pública.** Reporte de forma privada pelo GitHub Security
Advisories: aba **Security** do repositório → **Report a vulnerability**
([link direto](../../security/advisories/new)).

Inclua, se possível:

- versão do FrameTune e do Windows;
- descrição do problema e do impacto;
- passos para reproduzir ou prova de conceito mínima.

Não inclua dados pessoais seus nem de terceiros. A resposta inicial deve vir
em alguns dias; a correção e a divulgação são combinadas no próprio advisory.

## Versões suportadas

Pré-alfa: só a versão mais recente publicada em Releases recebe correções.

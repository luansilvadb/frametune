<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-escuro.svg">
    <img src="assets/wordmark-claro.svg" alt="FrameTune" height="64">
  </picture>
</h1>

O FrameTune é um pré-voo para jogar. Ele ajusta o driver NVIDIA, a tela e o Windows, para menor input lag com frametime estável. A configuração dos jogos fica como você deixou. O Desfazer tudo volta ao que era antes.

Sem placa NVIDIA, o FrameTune também funciona: ajusta o Windows e não mexe no driver nem na tela.

O FrameTune liga as Otimizações para jogos em janela do Windows. Isso reduz a latência nos jogos DirectX 10 e 11 em janela ou sem bordas. Vale quando você reabre o jogo.

Se o agendamento de GPU acelerado por hardware (HAGS) do Windows estiver desligado e a placa suportar, o FrameTune também liga. Isso passa a valer quando você reiniciar o PC.

Se você desligar o HAGS no Windows, o FrameTune liga de novo ao abrir ou no logon, e isso também vale só depois de reiniciar. Para ele parar, use o Desfazer tudo, que volta o HAGS ao que era antes do app.

## Correções no Windows

Alguns programas e guias mudam valores do Windows que fazem mal para jogo. O FrameTune só corrige o que estiver assim. Se o valor voltar a ficar ruim, ele corrige de novo. O Desfazer tudo volta cada um ao valor de antes.

Sem reiniciar o PC:

- Modo de Jogo desligado. Vale no próximo jogo aberto.
- Trava de foco zerada, que deixa outro programa passar à frente do jogo. Vale no próximo logon.
- Descanso da CPU (CPU ociosa) ou estacionamento de núcleos desligado. Vale na hora.
- Nos Ryzen X3D de dois CCDs, como o 7950X3D, plano de energia diferente do Equilibrado, que a AMD recomenda. A troca vale na hora, também sobre planos do AtlasOS ou do fabricante do PC.

Só depois de reiniciar o PC:

- TRIM do SSD desligado.
- Arquivo de paginação desligado.
- Filas do mouse e do teclado reduzidas.
- Opções de depuração: preempção da GPU, DPC, TDR (a recuperação quando a placa de vídeo trava), HPET forçado e dynamic tick desligado.

## Correções no driver NVIDIA

Guias e programas também costumam deixar opções ruins no driver NVIDIA. O FrameTune corrige no perfil global e nos perfis dos jogos, só quando estão assim, e devolve o valor de fábrica da NVIDIA. O Desfazer tudo volta cada uma.

- Resizable BAR fora do que a NVIDIA definiu para o jogo.
- Shader cache desligado num jogo, ou com limite muito pequeno.
- Antialiasing forçado num jogo, ou supersampling de transparência forçado.
- FXAA forçado em tudo.
- Suavização SILK alta.
- GPU integrada forçada num jogo, no notebook.
- P-State 0 forçado, que prende a placa no desempenho máximo. Este vale depois de reiniciar o PC.

Depois de instalar um driver NVIDIA, o FrameTune reaplica os ajustes sozinho em cerca de 3 minutos. Com um jogo ou o próprio FrameTune aberto, isso fica para o próximo logon ou para quando o app for aberto.

## Checagem de pré-voo

Muita memória só chega à velocidade vendida com o XMP ou o EXPO ligado na BIOS. Com a opção desligada, ela roda mais devagar.

O FrameTune confere isso. Ele mostra uma linha na janela só quando a memória está claramente abaixo da velocidade do kit. Quando não dá para ter certeza, como em notebook ou com memória que ele não reconhece, não mostra nada.

Hoje ele reconhece memórias de computador de mesa da Corsair, Kingston (FURY e HyperX), TeamGroup (T-Force), Patriot (Viper), G.Skill, Crucial (só a linha Pro DDR5) e ADATA (XPG).

O FrameTune só avisa e não mexe na BIOS. Quem liga a opção é você, e o Desfazer tudo não a desliga. O ganho costuma ser de alguns por cento de FPS. Se o PC ficar instável com o XMP ou o EXPO, é só desligar de novo.

## Instalação

1. Baixe o MSI em [Releases](../../releases).
2. Execute. O MSI não é assinado, então clique em Mais informações e Executar assim mesmo se o Windows bloquear.
3. Ao terminar, o FrameTune abre sozinho. Depois, abra pelo Menu Iniciar.

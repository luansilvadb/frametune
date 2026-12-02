<p align="center">
  <img src="https://raw.githubusercontent.com/{{REPO}}/{{TAG}}/assets/png/nv-tuner-128.png" width="96" alt="nv-tuner">
</p>

<h2 align="center">nv-tuner {{TAG}}</h2>
<p align="center"><em>Ajuste automático do perfil do driver NVIDIA, por GPU e por jogo, sem você precisar medir nada.</em></p>

> **Status: pré-alfa.** Funciona, mas foi testado em pouquíssimas máquinas (uma GPU Turing, um driver): espere bugs. Tudo o que o app muda no driver pode ser desfeito com um clique.

## Novidades

{{NOVIDADES}}

## Instalação

1. Baixe **`{{MSI}}`** em *Assets*, logo abaixo.
2. (Opcional) Confira o SHA256, que deve ser `{{SHA256}}` (o mesmo do arquivo `.sha256`):
   ```powershell
   Get-FileHash .\{{MSI}} -Algorithm SHA256
   ```
3. Execute o MSI. O instalador **não é assinado**, então o Windows pode mostrar *"O Windows protegeu o computador"*: clique em **Mais informações → Executar assim mesmo**.
4. Aceite o UAC. Abra o **nv-tuner** pelo Menu Iniciar (ele pede administrador ao abrir, porque grava no driver).

**Atualizando da {{TAG_ANTERIOR}}?** Basta instalar por cima. O app confere atualizações sempre que é aberto.

## Como desfazer

- **Voltar o driver ao estado original:** clique em **Desfazer tudo** no app.
- **Remover o app:** use antes o **Desfazer tudo** e depois *Configurações → Aplicativos*. Desinstalar sozinho deixa o perfil do driver como está.

## Requisitos

Windows 10/11 x64 · GPU NVIDIA com driver recente · as regras de DLSS só agem em jogos com DLSS.

---

**Changelog completo:** https://github.com/{{REPO}}/compare/{{TAG_ANTERIOR}}...{{TAG}}

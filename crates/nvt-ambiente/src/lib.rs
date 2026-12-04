//! Ambiente de medição do `nvt-medir`: aplica as regras da árvore de trabalho
//! (ou de outra revisão) com o avaliador e o motor da biblioteca `nv_tuner`,
//! sem a janela, guarda os originais, confere a base antes de cada sessão e
//! desfaz tudo no fim.

// Dependência declarada desde o A1.0 (o A4 escreve a API que a usa).
use nv_tuner as _;

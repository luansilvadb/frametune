//! Lógica pura da cena do `nvt-bevy`, sem Bevy e sem `unsafe`, testável no
//! workspace: fases de carga ([`carga`]), câmera e luzes ([`camera`]),
//! layout da cidade ([`sorteio`]), texturas procedurais ([`texturas`]),
//! opções de linha de comando ([`opcoes`]) e contrato de saída
//! ([`contrato`]: resumo JSON e `.quadros` lidos pelo `nvt-medir`).
//!
//! Tudo depende só do tempo `t` (s) e da semente: duas execuções desenham o
//! mesmo percurso, qualquer que seja o FPS. A carga e a câmera são as mesmas
//! do `nvt-sim` (mesma matemática, bit a bit).

#![forbid(unsafe_code)]

pub mod camera;
pub mod carga;
pub mod contrato;
pub mod opcoes;
pub mod sorteio;
pub mod texturas;

pub use camera::{Mat, camera, luz, olho_e_alvo};
pub use carga::{AQUECIMENTO, Carga, Fase, carga, fase};
pub use contrato::{Resumo, gravar_quadros, ler_quadros, linha_resumo};
pub use opcoes::{Api, Opcoes, opcoes};
pub use sorteio::{Predio, Sorteio, predios};
pub use texturas::texturas;

/// Texto da cena do `nvt-bevy` no resumo (campo `cena`): versão da cena,
/// latência, pipeline e semente. Muda junto com o campo `cena` de
/// `contrato/resumo-bevy.json` e com a cópia `sim::CENA_BEVY` do `nvt-medir`
/// (fixado na fase B5); execuções com cenas diferentes não se comparam.
pub const CENA_BEVY: &str = "nvt-bevy 1 (cidade procedural, semente 1)";

/// Latência máxima de quadros padrão (`--latencia`), a de [`CENA_BEVY`].
/// Provisória até a fase B5.
pub const LATENCIA_PADRAO: u32 = 2;

/// Pipelined rendering padrão (`--pipeline`), o de [`CENA_BEVY`]. Provisório
/// até a fase B5.
pub const PIPELINE_PADRAO: bool = false;

/// Semente padrão do layout (`--semente`), a de [`CENA_BEVY`].
pub const SEMENTE_PADRAO: u64 = 1;

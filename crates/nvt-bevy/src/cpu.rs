//! Carga de CPU por quadro: trabalho determinístico fixo por fase
//! (`nvt_cena::Carga::trabalho_cpu`) e, na fase presa na CPU, as draws
//! separadas ([`LoteCpu`], com `NoAutomaticBatching`).

use std::hint::black_box;

use bevy::prelude::*;
use nvt_cena::Sorteio;

/// Entidade desenhada numa draw própria na fase presa na CPU (só visível
/// nela): custo do driver por draw, como os lotes do `nvt-sim`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LoteCpu;

/// `passos` números do xorshift64* somados: a mesma quantidade de trabalho
/// em toda máquina e todo FPS.
pub fn trabalho(passos: u32) -> u64 {
    let mut s = Sorteio::novo(black_box(1));
    (0..black_box(passos)).fold(0u64, |soma, _| soma.wrapping_add(s.proximo()))
}

/// Faz o trabalho de CPU do quadro.
pub fn trabalhar(passos: u32) {
    black_box(trabalho(passos));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn trabalho_deterministico() {
        assert_eq!(trabalho(0), 0);
        assert_eq!(trabalho(1000), trabalho(1000));
        assert_ne!(trabalho(1000), trabalho(1001));
    }
}

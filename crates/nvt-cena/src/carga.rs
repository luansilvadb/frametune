//! Carga de cada quadro: as quatro fases do `nvt-sim` (mesma função do
//! tempo), com o que o `nvt-bevy` desenha em cada uma.

/// Draw calls separadas por quadro na fase presa na CPU (como os
/// `LOTES_CPU` do `nvt-sim`). No Bevy cada uma custa ~4 µs de GPU (draw
/// indireta): com 4096 a fase ficava presa na GPU (fase B,
/// `regras/candidatos-drs.md`).
pub const DRAWS_CPU: u32 = 2048;

/// Luzes pontuais na carga mais pesada (o máximo da cena).
pub const LUZES_MAX: u32 = 32;

/// O que um quadro desenha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carga {
    /// Amostras de textura por pixel no laço do material (custo na GPU).
    pub amostras: f32,
    /// Passos do trabalho de CPU determinístico do quadro (fixo por fase:
    /// a quantidade de trabalho não depende do FPS nem da máquina).
    pub trabalho_cpu: u32,
    /// Draw calls por quadro: `None` = em lote (instanciado, uma por
    /// material); `Some(n)` = `n` draws separadas (`NoAutomaticBatching`).
    pub draws: Option<u32>,
    /// Luzes pontuais acesas.
    pub luzes: u32,
}

/// Carga efetiva num instante: a quarta fase do ciclo alterna
/// [`Fase::Pesada`] e [`Fase::Leve`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fase {
    /// Pesada e estável na GPU.
    Pesada,
    /// Leve e estável (FPS alto, fila de quadros em evidência).
    Leve,
    /// Presa na CPU (muitas draw calls pequenas: custo do driver).
    Cpu,
}

impl Fase {
    /// O que o `nvt-bevy` desenha nesta fase.
    pub fn carga(self) -> Carga {
        match self {
            Fase::Pesada => PESADA,
            Fase::Leve => LEVE,
            Fase::Cpu => CPU,
        }
    }
}

/// Carga pesada na GPU (com 96 amostras a GPU leva 7–8 ms por quadro, perto
/// do dobro do custo de CPU do quadro nas duas APIs; com 24 o DX12 com DXC
/// ficava preso na CPU).
pub const PESADA: Carga = Carga {
    amostras: 96.0,
    trabalho_cpu: 50_000,
    draws: None,
    luzes: LUZES_MAX,
};

/// Carga leve.
pub const LEVE: Carga = Carga {
    amostras: 2.0,
    trabalho_cpu: 50_000,
    draws: None,
    luzes: 4,
};

/// Carga presa na CPU (o trabalho do quadro passa do tempo de GPU das
/// [`DRAWS_CPU`] draws).
pub const CPU: Carga = Carga {
    amostras: 1.0,
    trabalho_cpu: 10_000_000,
    draws: Some(DRAWS_CPU),
    luzes: 4,
};

/// Carga do aquecimento antes do t0: a mais pesada, para levar clocks e
/// temperatura ao regime da medição.
pub const AQUECIMENTO: Carga = PESADA;

/// Fase no instante `t`, num ciclo de `ciclo` segundos que se repete. Fases,
/// cada uma um quarto do ciclo:
/// 1. pesada e estável (GPU);
/// 2. leve e estável (FPS alto, fila de frames em evidência);
/// 3. presa na CPU (muitas draw calls pequenas: custo do driver);
/// 4. alternando pesada/leve (clocks e energia), a cada segundo ou a cada
///    oitavo do ciclo, o que for menor.
///
/// Mesma matemática da `comum::carga` do `nvt-sim` (equivalência bit a bit
/// exigida pela fase A5). Com o ciclo igual à duração da sessão, cada fase
/// ocupa um quarto dela.
pub fn fase(t: f32, ciclo: f32) -> Fase {
    let ciclo = ciclo.max(0.1);
    let dentro = t.rem_euclid(ciclo);
    match ((dentro / ciclo * 4.0) as u32).min(3) {
        0 => Fase::Pesada,
        1 => Fase::Leve,
        2 => Fase::Cpu,
        _ => {
            let troca = (ciclo / 8.0).min(1.0);
            if ((t / troca) as u32) % 2 == 0 {
                Fase::Pesada
            } else {
                Fase::Leve
            }
        }
    }
}

/// Carga no instante `t` (veja [`fase`]).
pub fn carga(t: f32, ciclo: f32) -> Carga {
    fase(t, ciclo).carga()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fases_da_carga() {
        assert_eq!(carga(1.0, 60.0), PESADA);
        assert_eq!(carga(20.0, 60.0), LEVE);
        assert_eq!(carga(35.0, 60.0), CPU);
        assert_eq!(carga(46.5, 60.0), PESADA);
        assert_eq!(carga(47.5, 60.0), LEVE);
    }

    #[test]
    fn fases_em_ciclo_curto() {
        // Ciclo de 6 s: 1,5 s por fase, alternância a cada 0,75 s.
        for volta in [0.0, 6.0, 12.0] {
            assert_eq!(fase(volta + 0.5, 6.0), Fase::Pesada);
            assert_eq!(fase(volta + 2.0, 6.0), Fase::Leve);
            assert_eq!(fase(volta + 3.5, 6.0), Fase::Cpu);
            assert_eq!(fase(volta + 4.6, 6.0), Fase::Pesada);
            assert_eq!(fase(volta + 5.5, 6.0), Fase::Leve);
        }
        // Cada fase ocupa a mesma fração de três ciclos inteiros.
        let passos = 18_000;
        let conta = |f: Fase| {
            (0..passos)
                .filter(|i| fase(*i as f32 * 18.0 / passos as f32, 6.0) == f)
                .count() as f64
                / passos as f64
        };
        assert!((conta(Fase::Cpu) - 0.25).abs() < 0.01);
        assert!((conta(Fase::Leve) - 0.375).abs() < 0.01);
        assert!((conta(Fase::Pesada) - 0.375).abs() < 0.01);
    }

    #[test]
    fn aquecimento_e_a_mais_pesada() {
        for c in [PESADA, LEVE, CPU] {
            assert!(AQUECIMENTO.amostras >= c.amostras);
            assert!(AQUECIMENTO.luzes >= c.luzes);
        }
        assert!(AQUECIMENTO.amostras > LEVE.amostras.max(CPU.amostras));
        assert!(AQUECIMENTO.luzes > LEVE.luzes.max(CPU.luzes));
        assert_eq!(AQUECIMENTO.luzes, LUZES_MAX);
    }

    #[test]
    fn so_a_fase_da_cpu_separa_as_draws() {
        assert_eq!(CPU.draws, Some(DRAWS_CPU));
        assert_eq!(PESADA.draws, None);
        assert_eq!(LEVE.draws, None);
        assert!(CPU.trabalho_cpu > PESADA.trabalho_cpu.max(LEVE.trabalho_cpu));
    }
}

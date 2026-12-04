//! O que a cena tem de igual em todas as APIs: carga de cada fase, câmera,
//! texturas e o contrato de cada backend.
//!
//! A fase de cada instante, a câmera e as texturas vêm do `nvt-cena` (as
//! mesmas do `nvt-bevy`), idênticas bit a bit às que o `nvt-sim` tinha antes
//! (conferido em `equivalencia.rs`); a carga de cada fase é a do `nvt-sim`.

use nvt_cena::Fase;

pub use nvt_cena::texturas::{CAMADAS, TEXTURA, mips, texturas};
pub use nvt_cena::{Mat, camera};

/// Chão + prédios.
pub const INSTANCIAS: u32 = 1 + 200 * 100;
/// Draw calls pedidas por quadro na fase presa na CPU (saem 4001: lotes
/// iguais de 5 instâncias). Cada uma troca de pixel shader e de constantes,
/// como um jogo com muitos objetos pequenos.
pub const LOTES_CPU: u32 = 4096;
/// Cor de fundo (céu).
pub const CEU: [f32; 4] = [0.45, 0.6, 0.8, 1.0];

/// O que um quadro desenha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carga {
    /// Amostras de textura por pixel (custo na GPU).
    pub amostras: f32,
    /// Draw calls por quadro; `None` = uma por variante de pixel shader.
    pub lotes: Option<u32>,
}

const PESADA: Carga = Carga {
    amostras: 24.0,
    lotes: None,
};
const LEVE: Carga = Carga {
    amostras: 2.0,
    lotes: None,
};
const CPU: Carga = Carga {
    amostras: 1.0,
    lotes: Some(LOTES_CPU),
};

/// Carga no instante `t`, num ciclo de `ciclo` segundos que se repete
/// (fase de [`nvt_cena::fase`]). Fases, cada uma um quarto do ciclo:
/// 1. pesada e estável (GPU);
/// 2. leve e estável (FPS alto, fila de frames em evidência);
/// 3. presa na CPU (muitas draw calls pequenas: custo do driver);
/// 4. alternando pesada/leve (clocks e energia), a cada segundo ou a cada
///    oitavo do ciclo, o que for menor.
///
/// Com o ciclo igual à duração da sessão, cada fase ocupa um quarto dela.
pub fn carga(t: f32, ciclo: f32) -> Carga {
    match nvt_cena::fase(t, ciclo) {
        Fase::Pesada => PESADA,
        Fase::Leve => LEVE,
        Fase::Cpu => CPU,
    }
}

/// Carga do aquecimento antes do t0: a mais pesada, para levar clocks e
/// temperatura ao regime da medição.
pub const AQUECIMENTO: Carga = PESADA;

/// Lotes de um quadro: `(primeira instância, quantidade, variante)`.
pub fn lotes(c: Carga, variantes: u32) -> impl Iterator<Item = (u32, u32, usize)> {
    let variantes = variantes.max(1);
    let n = c.lotes.unwrap_or(variantes).clamp(1, INSTANCIAS);
    let por_lote = INSTANCIAS.div_ceil(n);
    (0..n)
        .map(move |i| (i * por_lote, i))
        .take_while(|(primeira, _)| *primeira < INSTANCIAS)
        .map(move |(primeira, i)| {
            (
                primeira,
                por_lote.min(INSTANCIAS - primeira),
                (i % variantes) as usize,
            )
        })
}

/// Um backend gráfico (D3D11, D3D12 ou Vulkan) desenhando a mesma cena.
pub trait Render {
    /// Cria os shaders do driver: `variantes` pixel shaders únicos. O código
    /// intermediário (DXBC/SPIR-V) vem do cache em `pasta`, para o tempo
    /// medido pelo chamador ser só o do driver.
    fn criar_shaders(&mut self, variantes: u32, pasta: &str) -> Result<(), String>;
    /// Desenha um quadro com todas as variantes e espera a GPU terminar.
    fn aquecer(&mut self) -> Result<(), String>;
    /// Desenha e apresenta o quadro do instante `t`.
    fn quadro(&mut self, t: f32, c: Carga) -> Result<(), String>;
    /// A apresentação permite tearing (sem V-Sync)?
    fn tearing(&self) -> bool;
}

/// FNV-1a de 64 bits (chaves do cache de shaders).
pub fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Constantes de um quadro, iguais em todas as APIs (80 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Quadro {
    pub vp: Mat,
    /// x = tempo (s), y = amostras de textura por pixel.
    pub p: [f32; 4],
}

impl Quadro {
    pub fn novo(t: f32, c: Carga, largura: u32, altura: u32) -> Self {
        Self {
            vp: camera(t, largura as f32 / altura.max(1) as f32),
            p: [t, c.amostras, 0.0, 0.0],
        }
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `Quadro` é repr(C) só com f32, sem padding.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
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
            assert_eq!(carga(volta + 0.5, 6.0), PESADA);
            assert_eq!(carga(volta + 2.0, 6.0), LEVE);
            assert_eq!(carga(volta + 3.5, 6.0), CPU);
            assert_eq!(carga(volta + 4.6, 6.0), PESADA);
            assert_eq!(carga(volta + 5.5, 6.0), LEVE);
        }
        // Cada fase ocupa a mesma fração de dois ciclos inteiros.
        let passos = 12_000;
        let conta = |c: Carga| {
            (0..passos)
                .filter(|i| carga(*i as f32 * 12.0 / passos as f32, 6.0) == c)
                .count() as f64
                / passos as f64
        };
        assert!((conta(CPU) - 0.25).abs() < 0.01);
        assert!((conta(LEVE) - 0.375).abs() < 0.01);
        assert!((conta(PESADA) - 0.375).abs() < 0.01);
    }

    #[test]
    fn lotes_cobrem_todas_as_instancias() {
        for c in [PESADA, CPU] {
            let v: Vec<_> = lotes(c, 256).collect();
            let total: u32 = v.iter().map(|(_, q, _)| q).sum();
            assert_eq!(total, INSTANCIAS);
            assert!(v.iter().all(|(_, _, var)| *var < 256));
            assert_eq!(v[0].0, 0);
        }
        // Lotes iguais de ⌈instâncias/pedidos⌉; o último pode sobrar vazio.
        let esperado = |n: u32| INSTANCIAS.div_ceil(INSTANCIAS.div_ceil(n)) as usize;
        assert_eq!(lotes(CPU, 256).count(), esperado(LOTES_CPU));
        assert_eq!(lotes(PESADA, 256).count(), esperado(256));
        assert!(lotes(CPU, 256).count() > 4000);
    }

    #[test]
    fn camera_so_depende_do_tempo() {
        assert_eq!(camera(12.5, 16.0 / 9.0), camera(12.5, 16.0 / 9.0));
        assert_ne!(camera(12.5, 16.0 / 9.0), camera(13.0, 16.0 / 9.0));
    }

    #[test]
    fn ponto_a_frente_fica_na_tela() {
        let m = camera(0.0, 16.0 / 9.0);
        // 30 unidades à frente da câmera no instante 0.
        let p = [0.0f32, 3.0, 30.0, 1.0];
        let c: Vec<f32> = (0..4)
            .map(|i| (0..4).map(|k| m[i][k] * p[k]).sum())
            .collect();
        let (x, y, z) = (c[0] / c[3], c[1] / c[3], c[2] / c[3]);
        assert!(x.abs() <= 1.0 && y.abs() <= 1.0 && (0.0..=1.0).contains(&z));
    }

    #[test]
    fn texturas_tem_todos_os_niveis() {
        let n = texturas();
        assert_eq!(n.len() as u32, CAMADAS * mips());
        assert_eq!(n[0].len() as u32, TEXTURA * TEXTURA * 4);
        assert_eq!(n[mips() as usize - 1].len(), 4);
    }
}

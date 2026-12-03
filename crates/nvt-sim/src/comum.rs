//! O que a cena tem de igual em todas as APIs: carga de cada fase, câmera,
//! texturas e o contrato de cada backend.

/// Chão + prédios.
pub const INSTANCIAS: u32 = 1 + 200 * 100;
pub const TEXTURA: u32 = 1024;
pub const CAMADAS: u32 = 4;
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

/// Carga no instante `t`, num ciclo de `ciclo` segundos que se repete. Fases,
/// cada uma um quarto do ciclo:
/// 1. pesada e estável (GPU);
/// 2. leve e estável (FPS alto, fila de frames em evidência);
/// 3. presa na CPU (muitas draw calls pequenas: custo do driver);
/// 4. alternando pesada/leve (clocks e energia), a cada segundo ou a cada
///    oitavo do ciclo, o que for menor.
///
/// Com o ciclo igual à duração da sessão, cada fase ocupa um quarto dela.
pub fn carga(t: f32, ciclo: f32) -> Carga {
    let ciclo = ciclo.max(0.1);
    let dentro = t.rem_euclid(ciclo);
    match ((dentro / ciclo * 4.0) as u32).min(3) {
        0 => PESADA,
        1 => LEVE,
        2 => CPU,
        _ => {
            let troca = (ciclo / 8.0).min(1.0);
            if ((t / troca) as u32) % 2 == 0 {
                PESADA
            } else {
                LEVE
            }
        }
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

pub fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Quatro camadas 1024×1024 procedurais com a cadeia de mips completa, na
/// ordem (camada, mip) de cada nível, RGBA8.
pub fn texturas() -> Vec<Vec<u8>> {
    let mips = TEXTURA.ilog2() + 1;
    let mut niveis: Vec<Vec<u8>> = Vec::new();
    for camada in 0..CAMADAS {
        let mut base = vec![0u8; (TEXTURA * TEXTURA * 4) as usize];
        for y in 0..TEXTURA {
            for x in 0..TEXTURA {
                let xadrez = ((x / (16 << camada)) + (y / (16 << camada))) % 2;
                let ruido =
                    (fnv1a(&[(x & 0xff) as u8, (y & 0xff) as u8, camada as u8]) & 0x3f) as u8;
                let i = ((y * TEXTURA + x) * 4) as usize;
                // Dá a volta em 256, como o build release sempre fez.
                let v = (if xadrez == 0 { 40u8 } else { 200 }).wrapping_add(ruido);
                base[i] = v;
                base[i + 1] = v.wrapping_add((camada * 30) as u8);
                base[i + 2] = 255 - v;
                base[i + 3] = 255;
            }
        }
        let mut atual = base;
        let mut lado = TEXTURA;
        for _ in 0..mips {
            niveis.push(atual.clone());
            if lado == 1 {
                break;
            }
            let novo_lado = lado / 2;
            let mut proximo = vec![0u8; (novo_lado * novo_lado * 4) as usize];
            for y in 0..novo_lado {
                for x in 0..novo_lado {
                    for c in 0..4 {
                        let p =
                            |xx: u32, yy: u32| atual[((yy * lado + xx) * 4 + c) as usize] as u32;
                        let s = p(2 * x, 2 * y)
                            + p(2 * x + 1, 2 * y)
                            + p(2 * x, 2 * y + 1)
                            + p(2 * x + 1, 2 * y + 1);
                        proximo[((y * novo_lado + x) * 4 + c) as usize] = (s / 4) as u8;
                    }
                }
            }
            atual = proximo;
            lado = novo_lado;
        }
    }
    niveis
}

/// Número de mips da textura.
pub fn mips() -> u32 {
    TEXTURA.ilog2() + 1
}

pub type Mat = [[f32; 4]; 4];

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [[0.0; 4]; 4];
    for (i, linha) in r.iter_mut().enumerate() {
        for (j, v) in linha.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cruz(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn ponto(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normal(a: [f32; 3]) -> [f32; 3] {
    let l = ponto(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Câmera no instante `t` (só depende do tempo): voo baixo sobre a cidade,
/// olhando à frente e um pouco para baixo. Matriz por linhas, para
/// `clip = M · v`; profundidade 0..1, mão esquerda.
pub fn camera(t: f32, aspecto: f32) -> Mat {
    let z = (t * 25.0) % 700.0;
    let olho = [(t * 0.1).sin() * 300.0, 6.0 + (t * 0.5).sin() * 3.0, z];
    let alvo = [
        olho[0] + (t * 0.1 + 0.3).sin() * 10.0,
        olho[1] - 3.0,
        z + 30.0,
    ];
    let f = normal(sub(alvo, olho));
    let s = normal(cruz([0.0, 1.0, 0.0], f));
    let u = cruz(f, s);
    let vista = [
        [s[0], s[1], s[2], -ponto(s, olho)],
        [u[0], u[1], u[2], -ponto(u, olho)],
        [f[0], f[1], f[2], -ponto(f, olho)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let (perto, longe) = (0.5, 3000.0);
    let fy = 1.0 / (60f32.to_radians() / 2.0).tan();
    let proj = [
        [fy / aspecto, 0.0, 0.0, 0.0],
        [0.0, fy, 0.0, 0.0],
        [
            0.0,
            0.0,
            longe / (longe - perto),
            -perto * longe / (longe - perto),
        ],
        [0.0, 0.0, 1.0, 0.0],
    ];
    mul(&proj, &vista)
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

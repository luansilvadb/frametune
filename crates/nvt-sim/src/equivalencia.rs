//! Portão da fase A5: o `nvt-sim` usa as fases, a câmera e as texturas do
//! `nvt-cena` só porque elas são idênticas, bit a bit, às que ele tinha antes
//! (a cena "nvt-sim 3" do `auto::CENA` do `nvt-medir`, que não muda).
//!
//! Referências congeladas, gravadas antes da troca:
//! - [`antigo`]: cópia literal das funções do `comum` antes da troca
//!   (`carga`, `camera`, `texturas`, `mips`), comparada no mesmo binário (vale
//!   em qualquer CPU e CRT);
//! - [`TROCAS_6`], [`TROCAS_60`] e [`TEXTURAS_FNV`]: valores gravados, que não
//!   dependem da libm (só aritmética IEEE e inteiros). A câmera não tem tabela
//!   gravada: `sin` e `tan` vêm do CRT, cujo último bit pode variar conforme a
//!   CPU; ela é conferida contra a cópia.
//!
//! Se um teste daqui falhar, o `nvt-cena` mudou algo que o `nvt-sim` herda:
//! reverter a mudança ou devolver a implementação própria ao `nvt-sim` (se a
//! cena do `nvt-sim` mudar de propósito, mudar também o `auto::CENA`).
//!
//! O `nvt-sim` não tem luzes: nada a comparar com `nvt_cena::luz`.

use std::time::Duration;

use nvt_cena::Fase;

use crate::comum::{self, Carga, Quadro};

/// Cópia literal do `comum` antes da troca (fase A5). Não editar: é a
/// referência da cena "nvt-sim 3".
mod antigo {
    use crate::comum::Carga;

    pub const TEXTURA: u32 = 1024;
    pub const CAMADAS: u32 = 4;
    const LOTES_CPU: u32 = 4096;

    pub const PESADA: Carga = Carga {
        amostras: 24.0,
        lotes: None,
    };
    pub const LEVE: Carga = Carga {
        amostras: 2.0,
        lotes: None,
    };
    pub const CPU: Carga = Carga {
        amostras: 1.0,
        lotes: Some(LOTES_CPU),
    };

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

    fn fnv1a(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
            (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3)
        })
    }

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
                            let p = |xx: u32, yy: u32| {
                                atual[((yy * lado + xx) * 4 + c) as usize] as u32
                            };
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
}

/// Carga antiga do `nvt-sim` em cada fase do `nvt-cena` (só do teste).
fn da_fase(f: Fase) -> Carga {
    match f {
        Fase::Pesada => antigo::PESADA,
        Fase::Leve => antigo::LEVE,
        Fase::Cpu => antigo::CPU,
    }
}

/// Ciclos (s) conferidos: 6 (`CICLO_PADRAO` do medidor), 60 (sem `--ciclo`
/// o ciclo é a duração, 60 s por padrão), outros `--ciclo N` e durações, e
/// as bordas (abaixo de 0,1 s vale 0,1 s).
const CICLOS: [f32; 10] = [6.0, 60.0, 1.0, 2.0, 3.0, 12.0, 14.0, 30.0, 7.5, 0.05];

/// Resoluções (largura, altura) que dão o aspecto da câmera.
const TELAS: [(u32, u32); 7] = [
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
    (3440, 1440),
    (1920, 1200),
    (1024, 768),
];

/// Instantes conferidos (s): grade de 1 ms em [0, 130]; quadros a 144 Hz,
/// 240 Hz e 3000 FPS em [0, 14) como o relógio do `nvt-sim` os dá
/// (`Duration::as_secs_f32`); um em cada 4099 f32 de [0, 4000]; e 50 mil
/// sorteados em [0, 4000).
fn instantes() -> Vec<f32> {
    let mut v: Vec<f32> = (0..=130_000).map(|i| i as f32 / 1000.0).collect();
    for passo_ns in [6_944_444u64, 4_166_667, 333_333] {
        v.extend(
            (0..)
                .map(|i| Duration::from_nanos(i * passo_ns).as_secs_f32())
                .take_while(|t| *t < 14.0),
        );
    }
    v.extend((0..=4000f32.to_bits()).step_by(4099).map(f32::from_bits));
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    v.extend((0..50_000).map(|_| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 40) as f32 / (1u32 << 24) as f32 * 4000.0
    }));
    v
}

/// Bordas das fases de `ciclo` em [0, 2 ciclos + 2 s]: quartos do ciclo e
/// trocas da alternância, cada uma com os 3 f32 vizinhos de cada lado.
fn bordas(ciclo: f32) -> Vec<f32> {
    let c = ciclo.max(0.1);
    let troca = (c / 8.0).min(1.0);
    let quartos = (0..=8).map(|k| k as f32 * c / 4.0);
    let trocas = (0..)
        .map(|k| k as f32 * troca)
        .take_while(|t| *t <= 2.0 * c + 2.0);
    quartos
        .chain(trocas)
        .flat_map(|t| (-3..=3).map(move |d| f32::from_bits(t.to_bits().saturating_add_signed(d))))
        .collect()
}

fn bits_carga(c: Carga) -> (u32, Option<u32>) {
    (c.amostras.to_bits(), c.lotes)
}

fn bits_mat(m: &[[f32; 4]; 4]) -> [u32; 16] {
    let mut r = [0; 16];
    for (i, v) in m.iter().flatten().enumerate() {
        r[i] = v.to_bits();
    }
    r
}

/// Junta as diferenças e falha mostrando as primeiras.
fn conferir(diferencas: &[String], o_que: &str) {
    assert!(
        diferencas.is_empty(),
        "{o_que}: {} diferenças com a cena antiga do nvt-sim (\"nvt-sim 3\"); primeiras:\n{}",
        diferencas.len(),
        diferencas[..diferencas.len().min(20)].join("\n")
    );
}

#[test]
fn carga_e_camera_iguais_ao_nvt_cena() {
    let instantes = instantes();
    assert!(instantes.len() >= 400_000, "{}", instantes.len());

    let mut diferencas = Vec::new();
    for ciclo in CICLOS {
        for &t in instantes.iter().chain(&bordas(ciclo)) {
            let esperado = bits_carga(antigo::carga(t, ciclo));
            let cena = bits_carga(da_fase(nvt_cena::fase(t, ciclo)));
            let sim = bits_carga(comum::carga(t, ciclo));
            if cena != esperado || sim != esperado {
                diferencas.push(format!(
                    "carga t = {t:?} ({:#010x}), ciclo {ciclo}: antiga {esperado:?}, nvt-cena {cena:?}, nvt-sim {sim:?}",
                    t.to_bits()
                ));
            }
        }
    }
    conferir(&diferencas, "fase/carga");

    for (i, &t) in instantes.iter().enumerate() {
        let (l, a) = TELAS[i % TELAS.len()];
        let aspecto = l as f32 / a.max(1) as f32;
        let esperado = bits_mat(&antigo::camera(t, aspecto));
        let cena = bits_mat(&nvt_cena::camera(t, aspecto));
        let sim = bits_mat(&Quadro::novo(t, comum::AQUECIMENTO, l, a).vp);
        if cena != esperado || sim != esperado {
            diferencas.push(format!(
                "câmera t = {t:?} ({:#010x}), {l}×{a}: antiga {esperado:08x?}, nvt-cena {cena:08x?}, nvt-sim {sim:08x?}",
                t.to_bits()
            ));
        }
    }
    conferir(&diferencas, "câmera");
}

#[test]
fn texturas_iguais_ao_nvt_cena() {
    assert_eq!(
        (comum::TEXTURA, comum::CAMADAS, comum::mips()),
        (antigo::TEXTURA, antigo::CAMADAS, antigo::mips())
    );
    assert_eq!(
        (
            nvt_cena::texturas::TEXTURA,
            nvt_cena::texturas::CAMADAS,
            nvt_cena::texturas::mips()
        ),
        (antigo::TEXTURA, antigo::CAMADAS, antigo::mips())
    );
    let digest = |n: &[Vec<u8>]| {
        n.iter().fold(comum::fnv1a(&[]), |h, nivel| {
            let h = h ^ comum::fnv1a(&(nivel.len() as u64).to_le_bytes());
            h.rotate_left(7) ^ comum::fnv1a(nivel)
        })
    };
    let esperado = antigo::texturas();
    assert_eq!(digest(&esperado), TEXTURAS_FNV, "cópia antiga");
    let cena = nvt_cena::texturas();
    assert!(cena == esperado, "nvt-cena difere da textura antiga");
    let sim = comum::texturas();
    assert!(sim == esperado, "nvt-sim difere da textura antiga");
}

#[test]
fn fases_iguais_a_tabela_gravada() {
    for (ciclo, trocas, fim_ms) in [(6.0, TROCAS_6, 12_000), (60.0, TROCAS_60, 120_000)] {
        let mut diferencas = Vec::new();
        for ms in 0..fim_ms {
            let t = ms as f32 / 1000.0;
            let gravada = trocas.iter().rev().find(|(m, _)| *m <= ms).unwrap().1;
            let esperado = bits_carga(da_fase(gravada));
            let antiga = bits_carga(antigo::carga(t, ciclo));
            let cena = nvt_cena::fase(t, ciclo);
            let sim = bits_carga(comum::carga(t, ciclo));
            if antiga != esperado || cena != gravada || sim != esperado {
                diferencas.push(format!(
                    "{ms} ms, ciclo {ciclo}: gravada {gravada:?}, antiga {antiga:?}, nvt-cena {cena:?}, nvt-sim {sim:?}"
                ));
            }
        }
        conferir(&diferencas, "tabela de fases");
    }
}

/// Trocas de fase (ms, fase nova) na grade de 1 ms (`ms / 1000` em f32) de
/// [0, 12 s), ciclo 6 s; gravadas da cópia antiga antes da troca.
const TROCAS_6: &[(u32, Fase)] = &[
    (0, Fase::Pesada),
    (1500, Fase::Leve),
    (3000, Fase::Cpu),
    (4500, Fase::Pesada),
    (5250, Fase::Leve),
    (6000, Fase::Pesada),
    (7500, Fase::Leve),
    (9000, Fase::Cpu),
    (10500, Fase::Pesada),
    (11250, Fase::Leve),
];

/// Idem, [0, 120 s), ciclo 60 s.
const TROCAS_60: &[(u32, Fase)] = &[
    (0, Fase::Pesada),
    (15000, Fase::Leve),
    (30000, Fase::Cpu),
    (45000, Fase::Leve),
    (46000, Fase::Pesada),
    (47000, Fase::Leve),
    (48000, Fase::Pesada),
    (49000, Fase::Leve),
    (50000, Fase::Pesada),
    (51000, Fase::Leve),
    (52000, Fase::Pesada),
    (53000, Fase::Leve),
    (54000, Fase::Pesada),
    (55000, Fase::Leve),
    (56000, Fase::Pesada),
    (57000, Fase::Leve),
    (58000, Fase::Pesada),
    (59000, Fase::Leve),
    (60000, Fase::Pesada),
    (75000, Fase::Leve),
    (90000, Fase::Cpu),
    (105000, Fase::Leve),
    (106000, Fase::Pesada),
    (107000, Fase::Leve),
    (108000, Fase::Pesada),
    (109000, Fase::Leve),
    (110000, Fase::Pesada),
    (111000, Fase::Leve),
    (112000, Fase::Pesada),
    (113000, Fase::Leve),
    (114000, Fase::Pesada),
    (115000, Fase::Leve),
    (116000, Fase::Pesada),
    (117000, Fase::Leve),
    (118000, Fase::Pesada),
    (119000, Fase::Leve),
];

/// FNV-1a das texturas antigas (comprimento e bytes de cada nível, na
/// ordem de `texturas()`); gravado antes da troca.
const TEXTURAS_FNV: u64 = 0x8648_22a0_676b_01ee;

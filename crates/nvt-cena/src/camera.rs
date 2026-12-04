//! Trajetória da câmera e das luzes como função pura do tempo (porta da
//! `comum::camera` do `nvt-sim`, mesma matemática).
//!
//! Coordenadas do `nvt-sim`: Y para cima, Z para a frente (a cidade cresce em
//! Z). No Bevy (mão direita) os mesmos pontos servem direto (`Transform` em
//! `olho` olhando para `alvo`): a imagem sai espelhada em relação à do
//! `nvt-sim`, sem efeito na carga.

/// Matriz 4×4 por linhas, para `clip = M · v`.
pub type Mat = [[f32; 4]; 4];

/// Campo de visão vertical, em graus.
pub const FOV_Y_GRAUS: f32 = 60.0;
/// Plano de corte perto.
pub const PERTO: f32 = 0.5;
/// Plano de corte longe.
pub const LONGE: f32 = 3000.0;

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

/// Olho e alvo da câmera no instante `t`: voo baixo sobre a cidade, olhando
/// à frente e um pouco para baixo.
pub fn olho_e_alvo(t: f32) -> ([f32; 3], [f32; 3]) {
    let z = (t * 25.0) % 700.0;
    let olho = [(t * 0.1).sin() * 300.0, 6.0 + (t * 0.5).sin() * 3.0, z];
    let alvo = [
        olho[0] + (t * 0.1 + 0.3).sin() * 10.0,
        olho[1] - 3.0,
        z + 30.0,
    ];
    (olho, alvo)
}

/// Câmera no instante `t` (só depende do tempo), vista × projeção. Matriz
/// por linhas, para `clip = M · v`; profundidade 0..1, mão esquerda.
pub fn camera(t: f32, aspecto: f32) -> Mat {
    let (olho, alvo) = olho_e_alvo(t);
    let f = normal(sub(alvo, olho));
    let s = normal(cruz([0.0, 1.0, 0.0], f));
    let u = cruz(f, s);
    let vista = [
        [s[0], s[1], s[2], -ponto(s, olho)],
        [u[0], u[1], u[2], -ponto(u, olho)],
        [f[0], f[1], f[2], -ponto(f, olho)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let (perto, longe) = (PERTO, LONGE);
    let fy = 1.0 / (FOV_Y_GRAUS.to_radians() / 2.0).tan();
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

/// Posição da luz pontual `i` no instante `t`: gira à frente da câmera, a
/// alturas diferentes, para iluminar sempre o que está na tela.
pub fn luz(i: u32, t: f32) -> [f32; 3] {
    let (olho, _) = olho_e_alvo(t);
    let k = i as f32;
    // Ângulo áureo: luzes espalhadas em volta do centro.
    let giro = t * 0.8 + k * 2.399_963;
    // A distância à frente é sempre maior que o raio: nunca atrás do olho.
    let raio = 4.0 + (i % 5) as f32 * 2.0;
    let frente = 16.0 + (i % 8) as f32 * 8.0;
    [
        olho[0] + giro.cos() * raio,
        2.0 + (t * 1.7 + k).sin().abs() * 6.0,
        olho[2] + frente + giro.sin() * raio,
    ]
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::carga::LUZES_MAX;

    fn projetar(m: &Mat, p: [f32; 3]) -> [f32; 3] {
        let v = [p[0], p[1], p[2], 1.0];
        let c: Vec<f32> = (0..4)
            .map(|i| (0..4).map(|k| m[i][k] * v[k]).sum())
            .collect();
        [c[0] / c[3], c[1] / c[3], c[2] / c[3]]
    }

    fn na_tela(p: [f32; 3]) -> bool {
        p[0].abs() <= 1.0 && p[1].abs() <= 1.0 && (0.0..=1.0).contains(&p[2])
    }

    #[test]
    fn so_depende_do_tempo() {
        assert_eq!(camera(12.5, 16.0 / 9.0), camera(12.5, 16.0 / 9.0));
        assert_ne!(camera(12.5, 16.0 / 9.0), camera(13.0, 16.0 / 9.0));
        assert_eq!(luz(3, 12.5), luz(3, 12.5));
        assert_ne!(luz(3, 12.5), luz(3, 13.0));
        assert_ne!(luz(3, 12.5), luz(4, 12.5));
    }

    #[test]
    fn ponto_a_frente_fica_na_tela() {
        let m = camera(0.0, 16.0 / 9.0);
        // 30 unidades à frente da câmera no instante 0.
        assert!(na_tela(projetar(&m, [0.0, 3.0, 30.0])));
    }

    #[test]
    fn alvo_fica_no_centro_da_tela() {
        for t in [0.0, 3.3, 7.1, 11.9] {
            let (_, alvo) = olho_e_alvo(t);
            let p = projetar(&camera(t, 16.0 / 9.0), alvo);
            assert!(p[0].abs() < 1e-3 && p[1].abs() < 1e-3, "t = {t}: {p:?}");
        }
    }

    #[test]
    fn luzes_ficam_a_frente_da_camera() {
        for t in [0.0, 2.0, 5.5, 9.0] {
            let (olho, _) = olho_e_alvo(t);
            for i in 0..LUZES_MAX {
                let p = luz(i, t);
                assert!(p[2] > olho[2], "luz {i} em t = {t} atrás da câmera");
                assert!((2.0..=8.0).contains(&p[1]));
            }
        }
    }
}

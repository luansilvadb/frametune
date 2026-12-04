//! Texturas procedurais do chão e dos prédios (porta de `comum::texturas` do
//! `nvt-sim`, mesmos bytes): camadas RGBA8 com a cadeia de mips completa.

/// Lado de cada camada no nível 0, em texels.
pub const TEXTURA: u32 = 1024;
/// Camadas da textura (array).
pub const CAMADAS: u32 = 4;

fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Número de mips de cada camada (até 1×1).
pub fn mips() -> u32 {
    TEXTURA.ilog2() + 1
}

/// [`CAMADAS`] camadas [`TEXTURA`]×[`TEXTURA`] procedurais com a cadeia de
/// mips completa, na ordem (camada, mip) de cada nível, RGBA8. Concatenados,
/// os níveis formam os dados de uma textura array em ordem "camada
/// primeiro" (`TextureDataOrder::LayerMajor` do wgpu).
pub fn texturas() -> Vec<Vec<u8>> {
    let mips = mips();
    let mut niveis: Vec<Vec<u8>> = Vec::new();
    for camada in 0..CAMADAS {
        let mut base = vec![0u8; (TEXTURA * TEXTURA * 4) as usize];
        for y in 0..TEXTURA {
            for x in 0..TEXTURA {
                let xadrez = ((x / (16 << camada)) + (y / (16 << camada))) % 2;
                let ruido =
                    (fnv1a(&[(x & 0xff) as u8, (y & 0xff) as u8, camada as u8]) & 0x3f) as u8;
                let i = ((y * TEXTURA + x) * 4) as usize;
                // Dá a volta em 256, como o build release do nvt-sim sempre fez.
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tem_todos_os_niveis() {
        let n = texturas();
        assert_eq!(mips(), 11);
        assert_eq!(n.len() as u32, CAMADAS * mips());
        for camada in 0..CAMADAS as usize {
            let primeiro = camada * mips() as usize;
            for mip in 0..mips() as usize {
                let lado = (TEXTURA >> mip) as usize;
                assert_eq!(n[primeiro + mip].len(), lado * lado * 4);
            }
        }
        assert_eq!(n[0].len() as u32, TEXTURA * TEXTURA * 4);
        assert_eq!(n[mips() as usize - 1].len(), 4);
        // Opaca em todo nível; camadas diferentes.
        assert!(n.iter().all(|nivel| nivel.chunks(4).all(|px| px[3] == 255)));
        let m = mips() as usize;
        assert!((1..CAMADAS as usize).all(|c| n[c * m] != n[0]));
    }
}

//! Sorteio determinístico (xorshift64* com semente) e layout da cidade.
//!
//! A grade é a do `nvt-sim` (200 × 100 prédios a cada 8 unidades, à frente
//! da origem em Z); a semente escolhe largura, altura e material de cada um.

/// Colunas da grade de prédios (em X).
pub const COLUNAS: u32 = 200;
/// Fileiras da grade de prédios (em Z).
pub const FILEIRAS: u32 = 100;
/// Distância entre os centros de prédios vizinhos.
pub const ESPACO: f32 = 8.0;
/// Materiais distintos dos prédios (no DX12 o custo cresce por material:
/// a cena fica em ≤ 16).
pub const MATERIAIS: u32 = 16;

/// Gerador xorshift64* (Vigna). Não é criptográfico: só reprodutível.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sorteio(u64);

impl Sorteio {
    /// Gerador para `semente`. Sementes vizinhas dão sequências sem relação
    /// (a semente passa pelo splitmix64); a semente 0 também vale.
    pub fn novo(semente: u64) -> Self {
        let mut z = semente.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        // O estado do xorshift nunca pode ser 0.
        Self(if z == 0 { 0x9e37_79b9_7f4a_7c15 } else { z })
    }

    /// Próximo número de 64 bits.
    pub fn proximo(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Real uniforme em `[0, 1)`.
    pub fn real(&mut self) -> f32 {
        (self.proximo() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Inteiro uniforme em `[0, n)`; `0` quando `n == 0`.
    pub fn ate(&mut self, n: u32) -> u32 {
        (((self.proximo() >> 32) * u64::from(n)) >> 32) as u32
    }
}

/// Um prédio: caixa com a base no chão (`y = 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Predio {
    /// Centro da base em X.
    pub x: f32,
    /// Centro da base em Z.
    pub z: f32,
    /// Metade da largura (em X e em Z).
    pub meia_largura: f32,
    /// Altura total.
    pub altura: f32,
    /// Material em `0..MATERIAIS`.
    pub material: u32,
}

/// Os `COLUNAS × FILEIRAS` prédios da cidade para `semente`, em ordem de
/// fileira (Z) e coluna (X). Só depende da semente.
pub fn predios(semente: u64) -> Vec<Predio> {
    let mut s = Sorteio::novo(semente);
    (0..COLUNAS * FILEIRAS)
        .map(|k| Predio {
            x: (k % COLUNAS) as f32 * ESPACO - COLUNAS as f32 * ESPACO / 2.0,
            z: (k / COLUNAS) as f32 * ESPACO,
            meia_largura: 1.5 + s.real(),
            altura: 2.0 + s.real() * 12.0,
            material: s.ate(MATERIAIS),
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mesma_semente_mesmo_layout() {
        assert_eq!(predios(1), predios(1));
        assert_eq!(predios(0), predios(0));
        let mut a = Sorteio::novo(7);
        let mut b = Sorteio::novo(7);
        assert!((0..1000).all(|_| a.proximo() == b.proximo()));
    }

    #[test]
    fn semente_muda_layout() {
        let (a, b) = (predios(1), predios(2));
        assert_eq!(a.len(), b.len());
        let iguais = a.iter().zip(&b).filter(|(x, y)| x == y).count();
        assert!(iguais < a.len() / 100, "{iguais} prédios iguais");
        assert_ne!(Sorteio::novo(0).proximo(), Sorteio::novo(1).proximo());
    }

    #[test]
    fn predios_na_grade() {
        let p = predios(1);
        assert_eq!(p.len() as u32, COLUNAS * FILEIRAS);
        assert_eq!((p[0].x, p[0].z), (-800.0, 0.0));
        let ultimo = p[p.len() - 1];
        assert_eq!((ultimo.x, ultimo.z), (792.0, 792.0));
        for q in &p {
            assert!((1.5..=2.5).contains(&q.meia_largura));
            assert!((2.0..=14.0).contains(&q.altura));
            assert!(q.material < MATERIAIS);
        }
        // Todos os materiais aparecem.
        assert!((0..MATERIAIS).all(|m| p.iter().any(|q| q.material == m)));
    }

    #[test]
    fn real_e_ate_nos_limites() {
        let mut s = Sorteio::novo(42);
        for _ in 0..10_000 {
            assert!((0.0..1.0).contains(&s.real()));
            assert!(s.ate(3) < 3);
            assert_eq!(s.ate(0), 0);
        }
    }
}

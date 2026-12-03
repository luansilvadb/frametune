//! Teste U de Mann–Whitney exato, para comparar as sessões de um candidato
//! com as da base sem supor distribuição nenhuma.
//!
//! `U` conta os pares (candidato, base) em que o candidato foi **melhor**; um
//! empate conta meio par. Sob a hipótese nula (as sessões são
//! intercambiáveis), todas as `C(n+m, n)` ordens são igualmente prováveis e a
//! distribuição de `U` é exata. O valor p é `P(U ≥ U_obs)`, com `U_obs`
//! arredondado para baixo: um empate nunca ajuda o candidato.
//!
//! Faixas sem sobreposição com 3 contra 3 (a regra antiga) dão p = 1/20; com
//! 4 contra 4, p = 1/70.

/// Limiar da descoberta: equivale a faixas separadas com 4 sessões de cada.
pub const ALFA_DESCOBERTA: f64 = 1.0 / 70.0 + 1e-12;
/// Limiar para uma piora bloquear a promoção (tão sensível quanto a regra
/// antiga de 3 contra 3).
pub const ALFA_DANO: f64 = 1.0 / 20.0 + 1e-12;
/// Limiar da confirmação, com sessões novas de base e candidato.
pub const ALFA_CONFIRMA: f64 = 1.0 / 20.0 + 1e-12;

/// `cont[u]` = quantas ordens das `n + m` sessões dão `U = u`, com `U`
/// contando os pares em que uma das `m` é maior que uma das `n`.
pub fn contagens_u(n: usize, m: usize) -> Vec<u64> {
    // f[i][j] = distribuição para i e j sessões. O maior elemento ou é uma
    // das j (soma i pares) ou uma das i (não soma nada).
    let mut f: Vec<Vec<Vec<u64>>> = vec![vec![Vec::new(); m + 1]; n + 1];
    for linha in f.iter_mut() {
        linha[0] = vec![1];
    }
    for x in f[0].iter_mut() {
        *x = vec![1];
    }
    for i in 1..=n {
        for j in 1..=m {
            let mut d = vec![0u64; i * j + 1];
            for (u, c) in f[i - 1][j].iter().enumerate() {
                d[u] += c;
            }
            for (u, c) in f[i][j - 1].iter().enumerate() {
                d[u + i] += c;
            }
            f[i][j] = d;
        }
    }
    std::mem::take(&mut f[n][m])
}

/// `P(U ≥ u)` sob a hipótese nula, para `n` sessões de base e `m` de
/// candidato.
pub fn p_cauda(n: usize, m: usize, u: usize) -> f64 {
    let c = contagens_u(n, m);
    let total: u64 = c.iter().sum();
    let cauda: u64 = c.iter().skip(u).sum();
    cauda as f64 / total as f64
}

/// `U` do candidato: pares em que ele foi melhor (empate = meio par).
pub fn u_melhor(base: &[f64], cand: &[f64], maior_melhor: bool) -> f64 {
    let mut u = 0.0;
    for c in cand {
        for b in base {
            let melhor = if maior_melhor { c > b } else { c < b };
            if melhor {
                u += 1.0;
            } else if c == b {
                u += 0.5;
            }
        }
    }
    u
}

/// Valor p unilateral de o candidato ser melhor que a base.
pub fn p_melhor(base: &[f64], cand: &[f64], maior_melhor: bool) -> f64 {
    if base.is_empty() || cand.is_empty() {
        return 1.0;
    }
    let u = u_melhor(base, cand, maior_melhor).floor() as usize;
    p_cauda(base.len(), cand.len(), u)
}

/// Ainda dá para o candidato chegar a `p ≤ alfa` com `n_final` sessões de
/// base e `m_final` de candidato? No melhor caso, todo par novo é a favor
/// dele. Se nem assim, as sessões que faltam não mudam o veredito e o par pode
/// sair da agenda sem perder nada.
pub fn ainda_pode(
    base: &[f64],
    cand: &[f64],
    n_final: usize,
    m_final: usize,
    maior_melhor: bool,
    alfa: f64,
) -> bool {
    let (n, m) = (base.len(), cand.len());
    if n_final < n || m_final < m {
        return p_melhor(base, cand, maior_melhor) <= alfa;
    }
    let u_agora = u_melhor(base, cand, maior_melhor).floor() as usize;
    let u_max = u_agora + (n_final * m_final - n * m);
    p_cauda(n_final, m_final, u_max) <= alfa
}

#[cfg(test)]
mod testes {
    use super::*;

    fn binomial(n: u64, k: u64) -> u64 {
        (1..=k).fold(1, |a, i| a * (n - k + i) / i)
    }

    #[test]
    fn contagens_somam_todas_as_ordens() {
        for (n, m) in [(1, 1), (2, 3), (3, 3), (4, 4), (5, 5), (6, 4)] {
            let c = contagens_u(n, m);
            assert_eq!(c.len(), n * m + 1);
            assert_eq!(c.iter().sum::<u64>(), binomial((n + m) as u64, n as u64));
            // Simétrica.
            let r: Vec<u64> = c.iter().rev().copied().collect();
            assert_eq!(c, r);
        }
    }

    #[test]
    fn tabela_4x4_e_5x5() {
        // 4 contra 4 separados: 1/70.
        assert!((p_cauda(4, 4, 16) - 1.0 / 70.0).abs() < 1e-12);
        // Um par invertido: 2/70.
        assert!((p_cauda(4, 4, 15) - 2.0 / 70.0).abs() < 1e-12);
        // 3 contra 3 separados: 1/20, a regra antiga.
        assert!((p_cauda(3, 3, 9) - 1.0 / 20.0).abs() < 1e-12);
        // 5 contra 5: U ≥ 24 (um par invertido) passa a descoberta; U ≥ 23 não.
        assert!((p_cauda(5, 5, 24) - 2.0 / 252.0).abs() < 1e-12);
        assert!(p_cauda(5, 5, 24) <= ALFA_DESCOBERTA);
        assert!(p_cauda(5, 5, 23) > ALFA_DESCOBERTA);
    }

    #[test]
    fn separado_passa_e_sobreposto_nao() {
        let base = [10.0, 10.2, 10.1, 10.3];
        let melhor = [9.0, 9.1, 9.2, 9.3];
        assert!(p_melhor(&base, &melhor, false) <= ALFA_DESCOBERTA);
        // Maior é melhor: o mesmo candidato é pior.
        assert!(p_melhor(&base, &melhor, true) > 0.5);
        // Um par invertido: p = 2/70, entre 1/70 e 1/20.
        let sobreposto = [9.0, 9.1, 9.2, 10.05];
        assert!(p_melhor(&base, &sobreposto, false) > ALFA_DESCOBERTA);
        assert!(p_melhor(&base, &sobreposto, false) <= ALFA_DANO);
    }

    #[test]
    fn empate_nunca_ajuda_o_candidato() {
        let base = [10.0, 11.0, 12.0, 13.0];
        // Todos melhores, menos um empate: U = 15,5 → conta como 15.
        let cand = [9.0, 8.0, 7.0, 10.0];
        assert!((u_melhor(&base, &cand, false) - 15.5).abs() < 1e-12);
        assert!((p_melhor(&base, &cand, false) - 2.0 / 70.0).abs() < 1e-12);
    }

    #[test]
    fn corte_so_tira_quem_nao_pode_mais_passar() {
        // 2 contra 2 separados: ainda pode chegar a 4 contra 4 separados.
        assert!(ainda_pode(
            &[10.0, 10.1],
            &[9.0, 9.1],
            4,
            4,
            false,
            ALFA_DESCOBERTA
        ));
        // Qualquer sobreposição em 2 contra 2 já impede 1/70 em 4 contra 4.
        assert!(!ainda_pode(
            &[10.0, 10.1],
            &[9.0, 10.05],
            4,
            4,
            false,
            ALFA_DESCOBERTA
        ));
        // Com 5 contra 5 no fim, um par invertido ainda passa.
        assert!(ainda_pode(
            &[10.0, 10.1],
            &[9.0, 10.05],
            5,
            5,
            false,
            ALFA_DESCOBERTA
        ));
    }
}

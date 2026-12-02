//! Métricas de cada sessão (CSV do PresentMon 2.x) e comparação com `base`.
//!
//! - FPS médio = 1000 / média do frametime (`MsBetweenPresents`).
//! - 1% low = 1000 / média do 1% de frametimes mais longos.
//! - Frametime p99 (posto mais próximo).
//! - Latência CPU→tela ("Display Latency" do PresentMon): do início do quadro
//!   na CPU até a tela, `TimeInMs + MsUntilDisplayed − CPUStartTimeInMs`, média
//!   e p99 dos quadros exibidos. Mede a fila de frames sem depender de mouse.
//! - Entrada→fóton (`MsAllInputToPhotonLatency`): média e p99 dos frames com
//!   valor, quando houver entrada real (capturas de jogo).
//!
//! Um candidato só conta como diferença real numa métrica quando as faixas
//! (mín..máx entre sessões) dele e da `base` não se sobrepõem.

use std::collections::BTreeMap;
use std::path::Path;

const COL_FRAMETIME: &str = "MsBetweenPresents";
const COL_ENTRADA: &str = "MsAllInputToPhotonLatency";
pub const MIN_SESSOES: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Sessao {
    pub rotulo: String,
    pub frames: usize,
    pub fps_medio: f64,
    pub low_1: f64,
    pub ft_p99: f64,
    pub tela_media: Option<f64>,
    pub tela_p99: Option<f64>,
    pub entrada_media: Option<f64>,
    pub entrada_p99: Option<f64>,
    /// Tempo de criação dos shaders no simulador (`<sessão>.json`), se houver.
    pub inicio_ms: Option<f64>,
    /// Modo de apresentação mais frequente (`PresentMode`).
    pub modo: String,
}

/// Modo em que a imagem vai direto para a tela, como num jogo em tela cheia.
pub const MODO_DIRETO: &str = "Hardware: Independent Flip";

fn media(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// Percentil pelo posto mais próximo; `v` ordenado.
fn percentil(v: &[f64], p: f64) -> f64 {
    let i = ((p / 100.0) * v.len() as f64).ceil() as usize;
    v[i.clamp(1, v.len()) - 1]
}

impl Sessao {
    pub fn de_arquivo(arquivo: &Path) -> Result<Self, String> {
        let texto = std::fs::read_to_string(arquivo).map_err(|e| e.to_string())?;
        let rotulo = arquivo
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit_once('-'))
            .map(|(r, _)| r.to_owned())
            .unwrap_or_default();
        let mut s = Self::de_csv(&rotulo, &texto)?;
        // Resumo do simulador ao lado do CSV.
        s.inicio_ms = std::fs::read_to_string(arquivo.with_extension("json"))
            .ok()
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
            .and_then(|v| v.get("inicio_ms")?.as_f64());
        Ok(s)
    }

    pub fn de_csv(rotulo: &str, texto: &str) -> Result<Self, String> {
        let mut linhas = texto.lines();
        let cab: Vec<&str> = linhas
            .next()
            .ok_or("CSV vazio")?
            .trim_start_matches('\u{feff}')
            .split(',')
            .collect();
        let col = |n: &str| cab.iter().position(|c| *c == n);
        let i_ft = col(COL_FRAMETIME).ok_or(format!("sem a coluna {COL_FRAMETIME}"))?;
        let i_en = col(COL_ENTRADA);
        let i_modo = col("PresentMode");
        let i_tela = (
            col("TimeInMs"),
            col("MsUntilDisplayed"),
            col("CPUStartTimeInMs"),
        );
        let mut tela = Vec::new();
        let mut modos: BTreeMap<String, usize> = BTreeMap::new();
        let mut ft = Vec::new();
        let mut en = Vec::new();
        for l in linhas {
            let c: Vec<&str> = l.split(',').collect();
            if let Some(m) = i_modo.and_then(|i| c.get(i)) {
                *modos.entry((*m).to_owned()).or_default() += 1;
            }
            if let (Some(a), Some(b), Some(d)) = i_tela {
                let num = |i: usize| c.get(i).and_then(|v| v.parse::<f64>().ok());
                // Quadro não exibido: MsUntilDisplayed vem como NA.
                if let (Some(t), Some(u), Some(s)) = (num(a), num(b), num(d)) {
                    let v = t + u - s;
                    if v > 0.0 {
                        tela.push(v);
                    }
                }
            }
            if let Some(v) = c.get(i_ft).and_then(|v| v.parse::<f64>().ok()) {
                if v > 0.0 {
                    ft.push(v);
                }
            }
            if let Some(v) = i_en
                .and_then(|i| c.get(i))
                .and_then(|v| v.parse::<f64>().ok())
            {
                if v > 0.0 {
                    en.push(v);
                }
            }
        }
        if ft.len() < 100 {
            return Err(format!(
                "só {} frames: o jogo estava aberto e com o nome de processo certo?",
                ft.len()
            ));
        }
        let fps_medio = 1000.0 / media(&ft);
        let mut ord = ft.clone();
        ord.sort_by(f64::total_cmp);
        let n1 = (ord.len() / 100).max(1);
        let low_1 = 1000.0 / media(&ord[ord.len() - n1..]);
        let ft_p99 = percentil(&ord, 99.0);
        en.sort_by(f64::total_cmp);
        tela.sort_by(f64::total_cmp);
        Ok(Self {
            rotulo: rotulo.to_owned(),
            frames: ft.len(),
            fps_medio,
            low_1,
            ft_p99,
            tela_media: (!tela.is_empty()).then(|| media(&tela)),
            tela_p99: (!tela.is_empty()).then(|| percentil(&tela, 99.0)),
            entrada_media: (!en.is_empty()).then(|| media(&en)),
            entrada_p99: (!en.is_empty()).then(|| percentil(&en, 99.0)),
            inicio_ms: None,
            modo: modos
                .into_iter()
                .max_by_key(|(_, n)| *n)
                .map(|(m, _)| m)
                .unwrap_or_default(),
        })
    }

    pub fn linha(&self) -> String {
        let en = |v: Option<f64>| v.map_or("—".into(), |v| format!("{v:.2}"));
        format!(
            "{:<28} {:>6} frames · FPS {:>7.1} · 1% low {:>7.1} · ft p99 {:>6.2} ms · CPU→tela média {} p99 {} ms · entrada→fóton média {} p99 {} ms",
            self.rotulo,
            self.frames,
            self.fps_medio,
            self.low_1,
            self.ft_p99,
            en(self.tela_media),
            en(self.tela_p99),
            en(self.entrada_media),
            en(self.entrada_p99)
        ) + if self.modo.is_empty() || self.modo == MODO_DIRETO {
            ""
        } else {
            " · AVISO: modo composto (sem flip independente)"
        }
    }
}

/// Uma métrica, e se maior é melhor.
type Metrica = (&'static str, fn(&Sessao) -> Option<f64>, bool);

const METRICAS: [Metrica; 8] = [
    ("FPS médio", |s| Some(s.fps_medio), true),
    ("1% low", |s| Some(s.low_1), true),
    ("frametime p99", |s| Some(s.ft_p99), false),
    ("CPU→tela média", |s| s.tela_media, false),
    ("CPU→tela p99", |s| s.tela_p99, false),
    ("entrada→fóton média", |s| s.entrada_media, false),
    ("entrada→fóton p99", |s| s.entrada_p99, false),
    ("início (shaders)", |s| s.inicio_ms, false),
];

fn mediana(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Veredito de uma métrica: candidato contra base.
#[derive(Debug, Clone, PartialEq)]
pub enum Veredito {
    Melhor,
    Pior,
    /// As faixas se sobrepõem.
    Ruido,
    /// Menos de `MIN_SESSOES` de um dos lados: sem veredito.
    Insuficiente,
}

/// Compara as sessões de um candidato com as da base numa métrica.
pub fn comparar(base: &[f64], cand: &[f64], maior_melhor: bool) -> (f64, Veredito) {
    let mb = mediana(base.to_vec());
    let mc = mediana(cand.to_vec());
    let delta = (mc - mb) / mb * 100.0;
    let (bmin, bmax) = faixa(base);
    let (cmin, cmax) = faixa(cand);
    let v = if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        Veredito::Insuficiente
    } else if cmin > bmax {
        if maior_melhor {
            Veredito::Melhor
        } else {
            Veredito::Pior
        }
    } else if cmax < bmin {
        if maior_melhor {
            Veredito::Pior
        } else {
            Veredito::Melhor
        }
    } else {
        Veredito::Ruido
    };
    (delta, v)
}

fn faixa(v: &[f64]) -> (f64, f64) {
    v.iter()
        .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)))
}

/// Sessões da pasta, agrupadas por rótulo.
pub fn sessoes(pasta: &Path) -> Result<BTreeMap<String, Vec<Sessao>>, String> {
    let mut grupos: BTreeMap<String, Vec<Sessao>> = BTreeMap::new();
    let mut arquivos: Vec<_> = std::fs::read_dir(pasta)
        .map_err(|e| format!("{}: {e}", pasta.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "csv"))
        .collect();
    arquivos.sort();
    for a in arquivos {
        match Sessao::de_arquivo(&a) {
            Ok(s) => grupos.entry(s.rotulo.clone()).or_default().push(s),
            Err(e) => eprintln!("ignorado {}: {e}", a.display()),
        }
    }
    Ok(grupos)
}

/// Piora mínima, em %, para a comparação entre execuções alarmar: abaixo
/// disso é variação entre execuções (temperatura, estado do sistema).
pub const PIORA_MINIMA_REGRESSAO: f64 = 5.0;

/// Métricas fora do alarme de regressão: o tempo de criação dos shaders é de
/// poucos milissegundos e oscila com o sistema.
const FORA_DA_REGRESSAO: &[&str] = &["início (shaders)"];

/// Linhas de comparação de `cand` contra `base`, uma por métrica, e se
/// alguma métrica de regressão piorou com faixas separadas e pelo menos
/// [`PIORA_MINIMA_REGRESSAO`].
pub fn comparacao(base: &[Sessao], cand: &[Sessao]) -> (Vec<String>, bool) {
    let mut linhas = Vec::new();
    let mut piorou = false;
    for (nome, f, maior_melhor) in METRICAS {
        let b: Vec<f64> = base.iter().filter_map(f).collect();
        let c: Vec<f64> = cand.iter().filter_map(f).collect();
        if b.is_empty() || c.is_empty() {
            continue;
        }
        let (delta, v) = comparar(&b, &c, maior_melhor);
        piorou |= v == Veredito::Pior
            && delta.abs() >= PIORA_MINIMA_REGRESSAO
            && !FORA_DA_REGRESSAO.contains(&nome);
        linhas.push(format!("  {nome:<22} {delta:>+7.2}%  {v:?}"));
    }
    (linhas, piorou)
}

/// Relatório de uma pasta: sessões e cada rótulo contra `base`.
pub fn texto(pasta: &Path) -> Result<String, String> {
    use std::fmt::Write;
    let grupos = sessoes(pasta)?;
    let mut t = String::new();
    for s in grupos.values().flatten() {
        let _ = writeln!(t, "{}", s.linha());
    }
    let Some(base) = grupos.get("base") else {
        let _ = writeln!(t, "\nsem sessões “base” para comparar.");
        return Ok(t);
    };
    for (rotulo, cand) in grupos.iter().filter(|(r, _)| *r != "base") {
        let _ = writeln!(
            t,
            "\n{rotulo} contra base ({} × {} sessões)",
            cand.len(),
            base.len()
        );
        if cand.len() < MIN_SESSOES || base.len() < MIN_SESSOES {
            let _ = writeln!(t, "  poucas sessões: são {MIN_SESSOES} de cada, no mínimo.");
        }
        for l in comparacao(base, cand).0 {
            let _ = writeln!(t, "{l}");
        }
    }
    Ok(t)
}

pub fn imprimir(pasta: &Path) -> Result<(), String> {
    print!("{}", texto(pasta)?);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn csv(fts: &[f64], entrada: Option<f64>) -> String {
        let mut s =
            String::from("\u{feff}Application,MsBetweenPresents,MsAllInputToPhotonLatency\n");
        for f in fts {
            let e = entrada.map_or("NA".into(), |e| e.to_string());
            s.push_str(&format!("jogo.exe,{f},{e}\n"));
        }
        s
    }

    #[test]
    fn metricas_de_uma_sessao() {
        // 990 frames de 4 ms e 10 de 10 ms.
        let mut fts = vec![4.0; 990];
        fts.extend([10.0; 10]);
        let s = Sessao::de_csv("base", &csv(&fts, Some(2.0))).unwrap();
        assert_eq!(s.frames, 1000);
        assert!((s.fps_medio - 1000.0 / 4.06).abs() < 1e-9);
        assert!((s.low_1 - 100.0).abs() < 1e-9);
        assert_eq!(s.ft_p99, 4.0);
        assert_eq!(s.entrada_media, Some(2.0));
    }

    #[test]
    fn latencia_cpu_ate_a_tela() {
        let mut s = String::from("TimeInMs,CPUStartTimeInMs,MsUntilDisplayed,MsBetweenPresents\n");
        for i in 0..200 {
            let t = f64::from(i) * 5.0;
            // Começa na CPU 1 ms antes do Present e aparece 9 ms depois dele.
            s.push_str(&format!("{t},{},{},5\n", t - 1.0, 9.0));
        }
        // Quadro não exibido: fica de fora.
        s.push_str("1000,999,NA,5\n");
        let x = Sessao::de_csv("base", &s).unwrap();
        assert_eq!(x.tela_media, Some(10.0));
        assert_eq!(x.tela_p99, Some(10.0));
        assert_eq!(x.entrada_media, None);
    }

    #[test]
    fn entrada_ausente_vira_none() {
        let s = Sessao::de_csv("base", &csv(&[5.0; 200], None)).unwrap();
        assert_eq!(s.entrada_media, None);
    }

    #[test]
    fn poucos_frames_e_erro() {
        assert!(Sessao::de_csv("base", &csv(&[5.0; 10], None)).is_err());
    }

    #[test]
    fn rotulo_vem_do_nome_do_arquivo() {
        let p =
            std::env::temp_dir().join(format!("shader-cache-ilimitado-{}.csv", std::process::id()));
        std::fs::write(&p, csv(&[5.0; 200], None)).unwrap();
        let s = Sessao::de_arquivo(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(s.rotulo, "shader-cache-ilimitado");
    }

    #[test]
    fn faixas_sobrepostas_sao_ruido() {
        let (_, v) = comparar(&[100.0, 102.0, 104.0], &[103.0, 105.0, 107.0], true);
        assert_eq!(v, Veredito::Ruido);
    }

    #[test]
    fn poucas_sessoes_nao_dao_veredito() {
        let (_, v) = comparar(&[100.0], &[200.0], true);
        assert_eq!(v, Veredito::Insuficiente);
    }

    #[test]
    fn faixas_separadas_decidem_pelo_sentido() {
        assert_eq!(
            comparar(&[100.0, 101.0, 102.0], &[110.0, 111.0, 112.0], true).1,
            Veredito::Melhor
        );
        // Frametime maior é pior.
        assert_eq!(
            comparar(&[4.0, 4.1, 4.2], &[5.0, 5.1, 5.2], false).1,
            Veredito::Pior
        );
    }
}

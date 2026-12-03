//! Métricas de cada sessão, comparação com `base` e veredito de cada
//! candidato.
//!
//! - Oscilação quadro a quadro: média de |ftᵢ − ftᵢ₋₁| / média dos dois, em %.
//!   Mede o quanto o ritmo dos quadros varia de um para o seguinte (engasgos e
//!   tremido), sem depender de as fases da cena serem mais pesadas ou leves.
//! - FPS médio = 1000 / média do frametime (`MsBetweenPresents`).
//! - 1% low = 1000 / média do 1% de frametimes mais longos.
//! - Frametime p99 (posto mais próximo).
//! - Latência CPU→tela: do início do quadro na CPU até a tela, média e p99
//!   dos quadros exibidos.
//! - Entrada→tela (simulador): da chegada de uma entrada até o quadro que a
//!   mostra na tela, média e p99 (veja `quadros.rs`).
//! - Entrada→fóton (`MsAllInputToPhotonLatency`): só em capturas de jogo com
//!   entrada real (`capturar`).
//!
//! **Trava.** Uma métrica só conta como diferença real pelo teste U exato
//! (`estatistica.rs`), com pelo menos [`MIN_SESSOES`] de cada lado:
//! - melhor: p ≤ 1/70 (faixas separadas com 4 contra 4) e ganho de pelo menos
//!   [`GANHO_MINIMO`] % na mediana;
//! - pior: p ≤ 1/20 e piora de pelo menos [`DANO_MINIMO`] %.
//!
//! O veredito segue a ordem de prioridade do projeto: **estabilidade do
//! frametime** (oscilação, frametime p99, 1% low) primeiro, depois latência,
//! depois FPS médio. O primeiro grupo com diferença real decide; uma piora de
//! estabilidade ou de latência junto de qualquer melhora é "misto" e vai para
//! decisão humana (perder FPS médio é aceito).
//!
//! **Confirmação.** Uma melhora só vale depois de se repetir em sessões novas
//! de base e candidato (`confirmacao/`), no mesmo grupo, com p ≤ 1/20.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::estatistica::{ALFA_CONFIRMA, ALFA_DANO, ALFA_DESCOBERTA, p_melhor};
use crate::quadros;

const COL_FRAMETIME: &str = "MsBetweenPresents";
const COL_ENTRADA: &str = "MsAllInputToPhotonLatency";
/// Sessões de cada lado para haver veredito.
pub const MIN_SESSOES: usize = 4;
/// Ganho mínimo, em %, para uma melhora contar.
pub const GANHO_MINIMO: f64 = 2.0;
/// Piora mínima, em %, para bloquear uma promoção.
pub const DANO_MINIMO: f64 = 1.0;
/// Pasta das sessões de confirmação, dentro da pasta de cada API.
pub const CONFIRMACAO: &str = "confirmacao";
/// Candidatos cortados da agenda, `<cenário>/<api>/<candidato>` por linha.
pub const CORTADOS: &str = "cortados.txt";

#[derive(Debug, Clone, PartialEq)]
pub struct Sessao {
    pub rotulo: String,
    pub frames: usize,
    /// Oscilação quadro a quadro, em %.
    pub oscilacao: f64,
    pub fps_medio: f64,
    pub low_1: f64,
    pub ft_p99: f64,
    pub tela_media: Option<f64>,
    pub tela_p99: Option<f64>,
    /// Entrada→tela do simulador.
    pub entrada_tela_media: Option<f64>,
    pub entrada_tela_p99: Option<f64>,
    /// Entrada→fóton do PresentMon (entrada real).
    pub entrada_media: Option<f64>,
    pub entrada_p99: Option<f64>,
    /// Tempo de criação dos shaders no simulador (`<sessão>.json`), se houver.
    pub inicio_ms: Option<f64>,
    /// Modo de apresentação mais frequente (`PresentMode`).
    pub modo: String,
}

/// A imagem vai direto para a tela, sem o compositor, como num jogo em tela
/// cheia? Todos os modos "Hardware…" do PresentMon: Independent Flip
/// (DXGI), Legacy Flip (Vulkan nativo, tela cheia exclusiva) e Hardware
/// Composed (planos de sobreposição).
pub fn modo_direto(modo: &str) -> bool {
    modo.starts_with("Hardware")
}

fn media(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// Percentil pelo posto mais próximo; `v` ordenado.
fn percentil(v: &[f64], p: f64) -> f64 {
    let i = ((p / 100.0) * v.len() as f64).ceil() as usize;
    v[i.clamp(1, v.len()) - 1]
}

/// Rótulo pelo nome do arquivo: `sem-sync-3.csv` → `sem-sync`.
fn rotulo_do_arquivo(arquivo: &Path) -> String {
    arquivo
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.rsplit_once('-'))
        .map(|(r, _)| r.to_owned())
        .unwrap_or_default()
}

/// Métricas a partir dos frametimes e das latências.
fn de_medidas(
    rotulo: &str,
    ft: Vec<f64>,
    mut tela: Vec<f64>,
    mut entrada: Vec<f64>,
    modo: String,
) -> Result<Sessao, String> {
    if ft.len() < 100 {
        return Err(format!(
            "só {} frames: o jogo estava aberto e com o nome de processo certo?",
            ft.len()
        ));
    }
    let fps_medio = 1000.0 / media(&ft);
    let oscilacao = oscilacao(&ft);
    let mut ord = ft.clone();
    ord.sort_by(f64::total_cmp);
    let n1 = (ord.len() / 100).max(1);
    let low_1 = 1000.0 / media(&ord[ord.len() - n1..]);
    let ft_p99 = percentil(&ord, 99.0);
    entrada.sort_by(f64::total_cmp);
    tela.sort_by(f64::total_cmp);
    Ok(Sessao {
        rotulo: rotulo.to_owned(),
        frames: ft.len(),
        oscilacao,
        fps_medio,
        low_1,
        ft_p99,
        tela_media: (!tela.is_empty()).then(|| media(&tela)),
        tela_p99: (!tela.is_empty()).then(|| percentil(&tela, 99.0)),
        entrada_tela_media: None,
        entrada_tela_p99: None,
        entrada_media: (!entrada.is_empty()).then(|| media(&entrada)),
        entrada_p99: (!entrada.is_empty()).then(|| percentil(&entrada, 99.0)),
        inicio_ms: None,
        modo,
    })
}

impl Sessao {
    /// Lê uma sessão. Com `<sessão>.quadros` ao lado (simulador novo), junta
    /// o CSV do PresentMon em QPC com os quadros do simulador; senão, lê o
    /// CSV em milissegundos (capturas de jogo e execuções antigas).
    pub fn de_arquivo(arquivo: &Path) -> Result<Self, String> {
        let rotulo = rotulo_do_arquivo(arquivo);
        let texto = std::fs::read_to_string(arquivo).map_err(|e| e.to_string())?;
        let json = std::fs::read_to_string(arquivo.with_extension("json")).ok();
        let quadros_txt = std::fs::read_to_string(arquivo.with_extension("quadros")).ok();
        if let (Some(json), Some(q)) = (&json, &quadros_txt) {
            let r = quadros::Resumo::de_json(json)?;
            let linhas = quadros::ler_csv(&texto, r.qpc_freq)?;
            let q = quadros::ler_quadros(q)?;
            return Self::de_simulador(&rotulo, &linhas, &q, &r);
        }
        let mut s = Self::de_csv(&rotulo, &texto)?;
        s.inicio_ms = json
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
            .and_then(|v| v.get("inicio_ms")?.as_f64());
        Ok(s)
    }

    pub fn de_simulador(
        rotulo: &str,
        linhas: &[quadros::Linha],
        q: &[(i64, i64)],
        r: &quadros::Resumo,
    ) -> Result<Self, String> {
        let m = quadros::medir(linhas, q, r)?;
        let mut s = de_medidas(rotulo, m.ft, m.tela, Vec::new(), m.modo)?;
        s.entrada_tela_media = m.entrada_media;
        s.entrada_tela_p99 = m.entrada_p99;
        s.inicio_ms = r.inicio_ms;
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
        let modo = modos
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(m, _)| m)
            .unwrap_or_default();
        de_medidas(rotulo, ft, tela, en, modo)
    }

    pub fn linha(&self) -> String {
        let en = |v: Option<f64>| v.map_or("—".into(), |v| format!("{v:.2}"));
        let mut t = format!(
            "{:<30} {:>6} frames · oscilação {:>5.2}% · FPS {:>7.1} · 1% low {:>7.1} · ft p99 {:>6.2} ms · CPU→tela média {} p99 {} ms",
            self.rotulo,
            self.frames,
            self.oscilacao,
            self.fps_medio,
            self.low_1,
            self.ft_p99,
            en(self.tela_media),
            en(self.tela_p99),
        );
        if self.entrada_tela_media.is_some() {
            t += &format!(
                " · entrada→tela média {} p99 {} ms",
                en(self.entrada_tela_media),
                en(self.entrada_tela_p99)
            );
        }
        if self.entrada_media.is_some() {
            t += &format!(
                " · entrada→fóton média {} p99 {} ms",
                en(self.entrada_media),
                en(self.entrada_p99)
            );
        }
        if !self.modo.is_empty() && !modo_direto(&self.modo) {
            t += &format!(" · modo {}", self.modo);
        }
        t
    }
}

/// Oscilação quadro a quadro, em %: média de |ftᵢ − ftᵢ₋₁| sobre a média
/// dos dois quadros.
fn oscilacao(ft: &[f64]) -> f64 {
    let n = ft.len().saturating_sub(1).max(1) as f64;
    ft.windows(2)
        .map(|w| (w[1] - w[0]).abs() / ((w[0] + w[1]) / 2.0))
        .sum::<f64>()
        / n
        * 100.0
}

/// Grupo de uma métrica, em ordem de prioridade no veredito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grupo {
    Estabilidade,
    Latencia,
    Fps,
    /// Mostrada, mas fora do veredito.
    Informativa,
}

/// Uma métrica, se maior é melhor, e o grupo.
pub type Metrica = (&'static str, fn(&Sessao) -> Option<f64>, bool, Grupo);

pub const METRICAS: [Metrica; 11] = [
    (
        "oscilação",
        |s| Some(s.oscilacao),
        false,
        Grupo::Estabilidade,
    ),
    (
        "frametime p99",
        |s| Some(s.ft_p99),
        false,
        Grupo::Estabilidade,
    ),
    ("1% low", |s| Some(s.low_1), true, Grupo::Estabilidade),
    (
        "entrada→tela média",
        |s| s.entrada_tela_media,
        false,
        Grupo::Latencia,
    ),
    (
        "entrada→tela p99",
        |s| s.entrada_tela_p99,
        false,
        Grupo::Latencia,
    ),
    ("CPU→tela média", |s| s.tela_media, false, Grupo::Latencia),
    ("CPU→tela p99", |s| s.tela_p99, false, Grupo::Latencia),
    (
        "entrada→fóton média",
        |s| s.entrada_media,
        false,
        Grupo::Latencia,
    ),
    (
        "entrada→fóton p99",
        |s| s.entrada_p99,
        false,
        Grupo::Latencia,
    ),
    ("FPS médio", |s| Some(s.fps_medio), true, Grupo::Fps),
    (
        "início (shaders)",
        |s| s.inicio_ms,
        false,
        Grupo::Informativa,
    ),
];

pub fn mediana(mut v: Vec<f64>) -> f64 {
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
    /// Sem diferença real.
    Ruido,
    /// Menos de `MIN_SESSOES` de um dos lados: sem veredito.
    Insuficiente,
}

/// Delta da mediana do candidato contra a da base, em %.
pub fn delta(base: &[f64], cand: &[f64]) -> f64 {
    let mb = mediana(base.to_vec());
    let mc = mediana(cand.to_vec());
    (mc - mb) / mb * 100.0
}

/// Compara as sessões de um candidato com as da base numa métrica, com
/// `alfa` como limiar da melhora.
pub fn comparar_com(base: &[f64], cand: &[f64], maior_melhor: bool, alfa: f64) -> (f64, Veredito) {
    let d = delta(base, cand);
    let ganho = if maior_melhor { d } else { -d };
    let v = if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        Veredito::Insuficiente
    } else if ganho >= GANHO_MINIMO && p_melhor(base, cand, maior_melhor) <= alfa {
        Veredito::Melhor
    } else if -ganho >= DANO_MINIMO && p_melhor(base, cand, !maior_melhor) <= ALFA_DANO {
        Veredito::Pior
    } else {
        Veredito::Ruido
    };
    (d, v)
}

/// [`comparar_com`] com o limiar da descoberta.
pub fn comparar(base: &[f64], cand: &[f64], maior_melhor: bool) -> (f64, Veredito) {
    comparar_com(base, cand, maior_melhor, ALFA_DESCOBERTA)
}

/// Sessões da pasta, agrupadas por rótulo.
pub fn sessoes(pasta: &Path) -> Result<BTreeMap<String, Vec<Sessao>>, String> {
    let mut grupos: BTreeMap<String, Vec<Sessao>> = BTreeMap::new();
    if !pasta.is_dir() {
        return Ok(grupos);
    }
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

/// Métricas em que o candidato ficou melhor, com o delta da mediana.
pub fn melhoras(base: &[Sessao], cand: &[Sessao]) -> Vec<(&'static str, f64)> {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa)
        .filter_map(|(nome, f, maior_melhor, _)| {
            let b: Vec<f64> = base.iter().filter_map(f).collect();
            let c: Vec<f64> = cand.iter().filter_map(f).collect();
            if b.is_empty() || c.is_empty() {
                return None;
            }
            match comparar(&b, &c, *maior_melhor) {
                (d, Veredito::Melhor) => Some((*nome, d)),
                _ => None,
            }
        })
        .collect()
}

/// Piora mínima, em %, para a comparação entre execuções alarmar: abaixo
/// disso é variação entre execuções (temperatura, estado do sistema).
pub const PIORA_MINIMA_REGRESSAO: f64 = 5.0;

/// Métricas fora do alarme de regressão: o tempo de criação dos shaders é de
/// poucos milissegundos e oscila com o sistema.
const FORA_DA_REGRESSAO: &[&str] = &["início (shaders)"];

/// Linhas de comparação de `cand` contra `base`, uma por métrica.
pub fn comparacao(base: &[Sessao], cand: &[Sessao]) -> Vec<String> {
    let mut linhas = Vec::new();
    for (nome, f, maior_melhor, _) in METRICAS {
        let b: Vec<f64> = base.iter().filter_map(f).collect();
        let c: Vec<f64> = cand.iter().filter_map(f).collect();
        if b.is_empty() || c.is_empty() {
            continue;
        }
        let (delta, v) = comparar(&b, &c, maior_melhor);
        linhas.push(format!("  {nome:<22} {delta:>+7.2}%  {v:?}"));
    }
    linhas
}

/// Base de agora contra a de uma execução anterior: linhas e se alguma
/// métrica piorou com p ≤ 1/70 e mais que `max(5 %, amplitude histórica)`.
/// `amplitude` dá, por métrica, a variação entre execuções já vista, em %.
pub fn regressao(
    anterior: &[Sessao],
    atual: &[Sessao],
    amplitude: impl Fn(&str) -> f64,
) -> (Vec<String>, bool) {
    let mut linhas = Vec::new();
    let mut piorou = false;
    for (nome, f, maior_melhor, grupo) in METRICAS {
        if grupo == Grupo::Informativa || FORA_DA_REGRESSAO.contains(&nome) {
            continue;
        }
        let b: Vec<f64> = anterior.iter().filter_map(f).collect();
        let c: Vec<f64> = atual.iter().filter_map(f).collect();
        if b.is_empty() || c.is_empty() {
            continue;
        }
        let d = delta(&b, &c);
        let piora = if maior_melhor { -d } else { d };
        let limite = PIORA_MINIMA_REGRESSAO.max(amplitude(nome));
        let alarme = b.len() >= MIN_SESSOES
            && c.len() >= MIN_SESSOES
            && piora >= limite
            && p_melhor(&b, &c, !maior_melhor) <= ALFA_DESCOBERTA;
        piorou |= alarme;
        linhas.push(format!(
            "  {nome:<22} {d:>+7.2}%{}",
            if alarme { "  PIOROU" } else { "" }
        ));
    }
    (linhas, piorou)
}

/// Efeito de um candidato numa API, pelo primeiro grupo com diferença real.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Efeito {
    Melhora(Grupo),
    Piora(Grupo),
    /// Uma melhora junto de uma piora de estabilidade ou de latência.
    Misto(Grupo),
    /// Melhora na descoberta que ainda não passou pela confirmação.
    Pendente(Grupo),
    /// Nenhuma métrica fora do ruído (ou a melhora não se repetiu na
    /// confirmação).
    Neutro,
    /// Menos de `MIN_SESSOES` de um dos lados.
    Insuficiente,
    /// Saiu da agenda no corte: em 2 contra 2 já não podia melhorar nada.
    Cortado,
}

fn nome_grupo(g: &Grupo) -> &'static str {
    match g {
        Grupo::Estabilidade => "estabilidade",
        Grupo::Latencia => "latência",
        Grupo::Fps => "FPS",
        Grupo::Informativa => "informativa",
    }
}

impl std::fmt::Display for Efeito {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Efeito::Melhora(x) => write!(f, "melhora ({})", nome_grupo(x)),
            Efeito::Piora(x) => write!(f, "piora ({})", nome_grupo(x)),
            Efeito::Misto(x) => write!(f, "misto ({})", nome_grupo(x)),
            Efeito::Pendente(x) => write!(f, "melhora ({}) sem confirmação", nome_grupo(x)),
            Efeito::Neutro => f.write_str("sem efeito"),
            Efeito::Insuficiente => f.write_str("sessões insuficientes"),
            Efeito::Cortado => f.write_str("sem chance de melhora (corte em 2 contra 2)"),
        }
    }
}

/// Efeito do candidato contra a base, com `alfa` como limiar da melhora.
pub fn efeito_com(base: &[Sessao], cand: &[Sessao], alfa: f64) -> Efeito {
    if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        return Efeito::Insuficiente;
    }
    // Por grupo: (alguma melhor, alguma pior).
    let mut por_grupo: BTreeMap<Grupo, (bool, bool)> = BTreeMap::new();
    for (_, f, maior_melhor, g) in METRICAS {
        if g == Grupo::Informativa {
            continue;
        }
        let b: Vec<f64> = base.iter().filter_map(f).collect();
        let c: Vec<f64> = cand.iter().filter_map(f).collect();
        if b.len() < MIN_SESSOES || c.len() < MIN_SESSOES {
            continue;
        }
        let e = por_grupo.entry(g).or_default();
        match comparar_com(&b, &c, maior_melhor, alfa).1 {
            Veredito::Melhor => e.0 = true,
            Veredito::Pior => e.1 = true,
            _ => {}
        }
    }
    let piora_protegida = |g: Grupo| {
        por_grupo
            .iter()
            .any(|(x, (_, pior))| *pior && *x != Grupo::Fps && *x != g)
    };
    for (g, (melhor, pior)) in &por_grupo {
        match (melhor, pior) {
            (true, true) => return Efeito::Misto(*g),
            (false, true) => return Efeito::Piora(*g),
            (true, false) if piora_protegida(*g) => return Efeito::Misto(*g),
            (true, false) => return Efeito::Melhora(*g),
            (false, false) => {}
        }
    }
    Efeito::Neutro
}

/// Efeito do candidato contra a base, com o limiar da descoberta.
pub fn efeito(base: &[Sessao], cand: &[Sessao]) -> Efeito {
    efeito_com(base, cand, ALFA_DESCOBERTA)
}

/// Efeito final numa API: uma melhora da descoberta só vale se a confirmação
/// (sessões novas) repetir a melhora no mesmo grupo.
pub fn efeito_confirmado(descoberta: Efeito, confirmacao: Option<Efeito>) -> Efeito {
    match (descoberta, confirmacao) {
        (Efeito::Melhora(g), None | Some(Efeito::Insuficiente)) => Efeito::Pendente(g),
        (Efeito::Melhora(g), Some(Efeito::Melhora(h))) if g == h => Efeito::Melhora(g),
        (Efeito::Melhora(g), Some(Efeito::Piora(_) | Efeito::Misto(_))) => Efeito::Misto(g),
        (Efeito::Melhora(_), Some(_)) => Efeito::Neutro,
        (e, _) => e,
    }
}

/// Decisão sobre um candidato, juntando as APIs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Decisao {
    /// Melhora confirmada em pelo menos uma API e não piora em nenhuma.
    Promover,
    /// Piora em alguma API e não melhora em nenhuma.
    Descartar,
    /// Melhora numa API e piora (ou fica misto) noutra: decisão humana.
    Consultar,
    SemEfeito,
    #[default]
    Insuficiente,
}

pub fn decisao(efeitos: &[Efeito]) -> Decisao {
    let validos: Vec<&Efeito> = efeitos
        .iter()
        .filter(|e| **e != Efeito::Insuficiente)
        .collect();
    if validos.is_empty() {
        return Decisao::Insuficiente;
    }
    let melhora = validos.iter().any(|e| matches!(e, Efeito::Melhora(_)));
    let pendente = validos.iter().any(|e| matches!(e, Efeito::Pendente(_)));
    let piora = validos.iter().any(|e| matches!(e, Efeito::Piora(_)));
    // Cortado conta como sem efeito: não melhora nada.
    let misto = validos.iter().any(|e| matches!(e, Efeito::Misto(_)));
    if misto || ((melhora || pendente) && piora) {
        Decisao::Consultar
    } else if pendente {
        Decisao::Insuficiente
    } else if melhora {
        Decisao::Promover
    } else if piora {
        Decisao::Descartar
    } else {
        Decisao::SemEfeito
    }
}

/// Texto da decisão; num rejulgamento (o candidato tira a regra `regra`), um
/// ganho quer dizer que a regra atrapalha.
pub fn texto_decisao(d: Decisao, regra: Option<&str>) -> String {
    match (d, regra) {
        (Decisao::Promover, None) => {
            "PROMOVER: melhora confirmada e não piora em nenhuma API".into()
        }
        (Decisao::Descartar, None) => "fora: piora".into(),
        (Decisao::SemEfeito, None) => "fora: sem ganho medido".into(),
        (Decisao::Promover, Some(r)) => {
            format!("TIRAR A REGRA `{r}`: sem ela ficou melhor, confirmado")
        }
        (Decisao::Descartar, Some(r)) => format!("regra `{r}` confirmada: sem ela piora"),
        (Decisao::SemEfeito, Some(r)) => {
            format!("regra `{r}` mantida: sem ela nada melhora no simulador")
        }
        (Decisao::Consultar, _) => {
            "CONSULTAR: melhora junto de uma piora (noutra API ou noutra métrica)".into()
        }
        (Decisao::Insuficiente, _) => format!(
            "insuficiente: {MIN_SESSOES} sessões de cada, no mínimo, e a melhora confirmada"
        ),
    }
}

/// Pastas `(cenário, api, caminho)` de uma execução: `<cenário>/<api>/` ou,
/// em execuções antigas, `<api>/` (cenário `livre`).
pub fn pastas_estratos(pasta: &Path) -> Vec<(String, String, PathBuf)> {
    let mut v = Vec::new();
    for a in crate::APIS {
        let p = pasta.join(a);
        if p.is_dir() {
            v.push(("livre".to_owned(), a.to_owned(), p));
        }
    }
    let mut cenarios: Vec<PathBuf> = std::fs::read_dir(pasta)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !crate::APIS.contains(&n))
        })
        .collect();
    cenarios.sort();
    for c in cenarios {
        let nome = c
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for a in crate::APIS {
            let p = c.join(a);
            if p.is_dir() {
                v.push((nome.clone(), a.to_owned(), p));
            }
        }
    }
    v
}

/// Efeito final de cada candidato em cada estrato de uma execução:
/// candidato → [(cenário/api, efeito)].
pub fn efeitos(pasta: &Path) -> Result<BTreeMap<String, Vec<(String, Efeito)>>, String> {
    let mut efeitos: BTreeMap<String, Vec<(String, Efeito)>> = BTreeMap::new();
    let cortados = std::fs::read_to_string(pasta.join(CORTADOS)).unwrap_or_default();
    let cortado = |estrato: &str, c: &str| {
        cortados
            .lines()
            .any(|l| l.trim() == format!("{estrato}/{c}"))
    };
    for (cenario, api, p) in pastas_estratos(pasta) {
        let grupos = sessoes(&p)?;
        let Some(base) = grupos.get("base") else {
            continue;
        };
        let conf = sessoes(&p.join(CONFIRMACAO))?;
        for (rotulo, cand) in grupos.iter().filter(|(r, _)| *r != "base") {
            let estrato = format!("{cenario}/{api}");
            if cortado(&estrato, rotulo) {
                efeitos
                    .entry(rotulo.clone())
                    .or_default()
                    .push((estrato, Efeito::Cortado));
                continue;
            }
            let descoberta = efeito(base, cand);
            let confirmacao = match (conf.get("base"), conf.get(rotulo)) {
                (Some(b), Some(c)) => Some(efeito_com(b, c, ALFA_CONFIRMA)),
                _ => None,
            };
            efeitos.entry(rotulo.clone()).or_default().push((
                format!("{cenario}/{api}"),
                efeito_confirmado(descoberta, confirmacao),
            ));
        }
    }
    Ok(efeitos)
}

/// Decisão de cada candidato de uma execução.
pub fn decisoes(pasta: &Path) -> Result<BTreeMap<String, Decisao>, String> {
    Ok(efeitos(pasta)?
        .into_iter()
        .map(|(c, v)| {
            let e: Vec<Efeito> = v.iter().map(|(_, e)| *e).collect();
            (c, decisao(&e))
        })
        .collect())
}

/// Relatório de uma execução: por cenário e API, quando houver subpastas,
/// com a decisão de cada candidato no fim; senão, a pasta como uma sessão
/// só (captura manual).
pub fn texto(pasta: &Path) -> Result<String, String> {
    use std::fmt::Write;
    let estratos = pastas_estratos(pasta);
    if estratos.is_empty() {
        return texto_pasta(pasta);
    }
    let mut t = String::new();
    for (cenario, api, p) in &estratos {
        let _ = writeln!(t, "══ {cenario} · {api} ══");
        t.push_str(&texto_pasta(p)?);
        let conf = p.join(CONFIRMACAO);
        if conf.is_dir() {
            let _ = writeln!(t, "\n── confirmação (sessões novas) ──");
            t.push_str(&texto_pasta(&conf)?);
        }
        t.push('\n');
    }
    let _ = writeln!(
        t,
        "══ decisão (estabilidade > latência > FPS; teste U exato, p ≤ 1/70 e confirmação) ══"
    );
    for (rotulo, por_estrato) in &efeitos(pasta)? {
        let lista: Vec<String> = por_estrato
            .iter()
            .map(|(a, e)| format!("{a}: {e}"))
            .collect();
        let e: Vec<Efeito> = por_estrato.iter().map(|(_, e)| *e).collect();
        let _ = writeln!(
            t,
            "{rotulo:<30} {}\n{:<30} → {}",
            lista.join(" · "),
            "",
            texto_decisao(decisao(&e), crate::candidatos::rejulga(rotulo))
        );
    }
    Ok(t)
}

/// Relatório de uma pasta: sessões e cada rótulo contra `base`.
fn texto_pasta(pasta: &Path) -> Result<String, String> {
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
        for l in comparacao(base, cand) {
            let _ = writeln!(t, "{l}");
        }
        let _ = writeln!(t, "  → {}", efeito(base, cand));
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
    fn sessao_do_simulador_pelos_arquivos() {
        let dir = std::env::temp_dir().join(format!("nvt-medir-sim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ms = 10_000i64;
        let mut csv = String::from(
            "Application,PresentMode,TimeInQPC,MsBetweenPresents,MsUntilDisplayed,CPUStartQPC\n",
        );
        let mut q = String::new();
        for k in 0..500i64 {
            let ini = 1_000_000 + k * 4 * ms;
            csv.push_str(&format!(
                "nvt-sim.exe,Hardware: Independent Flip,{},4.0,1.0,{ini}\n",
                ini + 3 * ms
            ));
            q.push_str(&format!("{},{}\n", ini + 3, ini + ms / 10));
        }
        let arq = dir.join("base-1.csv");
        std::fs::write(&arq, csv).unwrap();
        std::fs::write(dir.join("base-1.quadros"), q).unwrap();
        std::fs::write(
            dir.join("base-1.json"),
            format!(
                r#"{{"pid":1,"qpc_freq":10000000,"qpc_t0":1000000,"qpc_fim":{},"inicio_ms":3.0}}"#,
                1_000_000 + 500 * 4 * ms
            ),
        )
        .unwrap();
        let s = Sessao::de_arquivo(&arq).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(s.rotulo, "base");
        assert_eq!(s.frames, 500);
        // 3 + 1 − 0,1 ms até a tela, mais meio quadro (2 ms).
        assert!((s.entrada_tela_media.unwrap() - 5.9).abs() < 0.01);
        assert!((s.tela_media.unwrap() - 4.0).abs() < 1e-9);
        assert_eq!(s.inicio_ms, Some(3.0));
    }

    #[test]
    fn sobreposicao_e_ruido() {
        let (_, v) = comparar(
            &[100.0, 102.0, 104.0, 106.0],
            &[103.0, 105.0, 107.0, 109.0],
            true,
        );
        assert_eq!(v, Veredito::Ruido);
    }

    #[test]
    fn poucas_sessoes_nao_dao_veredito() {
        let (_, v) = comparar(&[100.0, 101.0, 102.0], &[200.0, 201.0, 202.0], true);
        assert_eq!(v, Veredito::Insuficiente);
    }

    #[test]
    fn ganho_pequeno_demais_e_ruido() {
        // Separado, mas só +1%: abaixo do ganho mínimo.
        let (_, v) = comparar(
            &[100.0, 100.1, 100.2, 100.3],
            &[101.2, 101.3, 101.4, 101.5],
            true,
        );
        assert_eq!(v, Veredito::Ruido);
    }

    #[test]
    fn piora_pesa_mais_que_melhora() {
        // Um par invertido (U = 15, p = 2/70) passa o limiar de piora (1/20),
        // mas o mesmo padrão a favor não passa o de melhora (1/70).
        let base = [100.0, 101.0, 102.0, 103.0];
        let pior = [95.0, 96.0, 97.0, 100.5];
        assert_eq!(comparar(&base, &pior, true).1, Veredito::Pior);
        let melhor = [104.5, 106.0, 107.0, 102.5];
        assert_eq!(comparar(&base, &melhor, true).1, Veredito::Ruido);
    }

    #[test]
    fn modos_hardware_sao_diretos() {
        assert!(modo_direto("Hardware: Independent Flip"));
        assert!(modo_direto("Hardware: Legacy Flip"));
        assert!(modo_direto("Hardware Composed: Independent Flip"));
        assert!(!modo_direto("Composed: Flip"));
    }

    #[test]
    fn oscilacao_mede_a_variacao_entre_quadros() {
        // Ritmo constante: zero.
        assert!(oscilacao(&[5.0; 10]).abs() < 1e-12);
        // 4 e 6 ms alternados: |6−4| / 5 = 40% em todo par.
        let alternado: Vec<f64> = (0..10)
            .map(|i| if i % 2 == 0 { 4.0 } else { 6.0 })
            .collect();
        assert!((oscilacao(&alternado) - 40.0).abs() < 1e-9);
    }

    fn sessao(oscilacao: f64, ft_p99: f64, fps: f64, tela: f64) -> Sessao {
        Sessao {
            rotulo: "x".into(),
            frames: 1000,
            oscilacao,
            fps_medio: fps,
            low_1: 100.0,
            ft_p99,
            tela_media: Some(tela),
            tela_p99: Some(tela * 2.0),
            entrada_tela_media: None,
            entrada_tela_p99: None,
            entrada_media: None,
            entrada_p99: None,
            inicio_ms: None,
            modo: String::new(),
        }
    }

    fn quatro(f: impl Fn(f64) -> Sessao) -> Vec<Sessao> {
        vec![f(0.0), f(0.1), f(0.2), f(0.3)]
    }

    #[test]
    fn estabilidade_decide_antes_de_fps() {
        let base = quatro(|d| sessao(10.0 + d, 5.0, 200.0 + d, 8.0));
        // Menos FPS, mas oscilação menor: melhora pela estabilidade.
        let cand = quatro(|d| sessao(7.0 + d, 5.0, 190.0 + d, 8.0));
        assert_eq!(efeito(&base, &cand), Efeito::Melhora(Grupo::Estabilidade));
        // Mais FPS, mas oscilação maior: piora.
        let cand = quatro(|d| sessao(13.0 + d, 5.0, 220.0 + d, 8.0));
        assert_eq!(efeito(&base, &cand), Efeito::Piora(Grupo::Estabilidade));
    }

    #[test]
    fn latencia_decide_quando_estabilidade_empata() {
        let base = quatro(|d| sessao(10.0 + d, 5.0, 200.0, 8.0 + d));
        let cand = quatro(|d| sessao(10.0 + d, 5.0, 190.0 + d, 6.0 + d));
        assert_eq!(efeito(&base, &cand), Efeito::Melhora(Grupo::Latencia));
    }

    #[test]
    fn grupo_com_melhora_e_piora_e_misto() {
        let base = quatro(|d| sessao(10.0 + d, 5.0 + d, 200.0, 8.0));
        let cand = quatro(|d| sessao(7.0 + d, 6.0 + d, 200.0, 8.0));
        assert_eq!(efeito(&base, &cand), Efeito::Misto(Grupo::Estabilidade));
    }

    #[test]
    fn piora_de_latencia_bloqueia_melhora_de_estabilidade() {
        // Oscilação menor, mas CPU→tela maior: misto, não melhora.
        let base = quatro(|d| sessao(10.0 + d, 5.0, 200.0, 8.0 + d));
        let cand = quatro(|d| sessao(7.0 + d, 5.0, 200.0, 12.0 + d));
        assert_eq!(efeito(&base, &cand), Efeito::Misto(Grupo::Estabilidade));
        // Já perder FPS médio é aceito.
        let cand = quatro(|d| sessao(7.0 + d, 5.0, 150.0 + d, 8.0 + d));
        assert_eq!(efeito(&base, &cand), Efeito::Melhora(Grupo::Estabilidade));
    }

    #[test]
    fn melhora_precisa_de_confirmacao() {
        let e = Grupo::Estabilidade;
        use Efeito::*;
        assert_eq!(efeito_confirmado(Melhora(e), None), Pendente(e));
        assert_eq!(efeito_confirmado(Melhora(e), Some(Melhora(e))), Melhora(e));
        assert_eq!(
            efeito_confirmado(Melhora(e), Some(Melhora(Grupo::Fps))),
            Neutro
        );
        assert_eq!(efeito_confirmado(Melhora(e), Some(Neutro)), Neutro);
        assert_eq!(efeito_confirmado(Melhora(e), Some(Piora(e))), Misto(e));
        assert_eq!(efeito_confirmado(Piora(e), None), Piora(e));
    }

    #[test]
    fn decisao_junta_as_apis() {
        use Efeito::*;
        let e = Grupo::Estabilidade;
        assert_eq!(decisao(&[Melhora(e), Neutro, Neutro]), Decisao::Promover);
        assert_eq!(
            decisao(&[Melhora(e), Piora(Grupo::Fps)]),
            Decisao::Consultar
        );
        assert_eq!(decisao(&[Neutro, Misto(e)]), Decisao::Consultar);
        assert_eq!(decisao(&[Piora(e), Neutro]), Decisao::Descartar);
        assert_eq!(decisao(&[Neutro, Neutro]), Decisao::SemEfeito);
        assert_eq!(decisao(&[Insuficiente]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Pendente(e), Neutro]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Pendente(e), Melhora(e)]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Cortado, Cortado]), Decisao::SemEfeito);
        assert_eq!(decisao(&[Cortado, Melhora(e)]), Decisao::Promover);
    }

    #[test]
    fn faixas_separadas_decidem_pelo_sentido() {
        assert_eq!(
            comparar(
                &[100.0, 101.0, 102.0, 103.0],
                &[110.0, 111.0, 112.0, 113.0],
                true
            )
            .1,
            Veredito::Melhor
        );
        // Frametime maior é pior.
        assert_eq!(
            comparar(&[4.0, 4.1, 4.2, 4.3], &[5.0, 5.1, 5.2, 5.3], false).1,
            Veredito::Pior
        );
    }

    #[test]
    fn regressao_respeita_a_amplitude_historica() {
        let ant = quatro(|d| sessao(10.0 + d, 5.0, 200.0 + d, 8.0));
        // FPS 7% menor, separado.
        let atual = quatro(|d| sessao(10.0 + d, 5.0, 186.0 + d, 8.0));
        assert!(regressao(&ant, &atual, |_| 0.0).1);
        // Com 9% de variação entre execuções já vista, 7% não alarma.
        assert!(!regressao(&ant, &atual, |_| 9.0).1);
    }
}

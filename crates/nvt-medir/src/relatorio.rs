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
//!
//! **Recusadas.** Sessão que não passa pela trava de validade (`quadros.rs`)
//! vira `<sessão>.recusada.*`, com o motivo em `recusadas.txt` da pasta; o
//! rótulo fica com menos sessões (pode virar insuficiente) e o relatório conta
//! e lista as recusadas por estrato e rótulo.
//!
//! **Máscara** (PRD §6.3). Grupo mascarado numa API (onde o controle positivo
//! não passou) sai do veredito dela; vem do `meta.json` da execução.
//!
//! **Corte e decisão** (PRD §6.1). Estrato cortado, insuficiente ou que não
//! chegou junto de melhora noutro estrato deixa o candidato insuficiente:
//! a piora ali não foi descartada.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::estatistica::{ALFA_CONFIRMA, ALFA_DANO, ALFA_DESCOBERTA, p_melhor};
use crate::quadros::{self, Trava};
use crate::sim::Simulador;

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
/// Sessões recusadas de uma pasta: `<sessão>\t<motivo>` por linha.
pub const RECUSADAS: &str = "recusadas.txt";
/// Candidatos que derrubaram ou travaram o simulador, na raiz da execução:
/// `<cenário>/<api>/<candidato>\t<motivo>` por linha.
pub const INSTAVEIS: &str = "instaveis.txt";
/// Marca do nome de uma sessão recusada (`base-3.recusada.csv`).
const MARCA_RECUSADA: &str = ".recusada";
/// Candidato do controle positivo de latência (PRD §6.3).
pub const CONTROLE_LATENCIA: &str = "sem-baixa-latencia";
/// Métricas que decidem o controle positivo.
const METRICAS_CONTROLE: [&str; 2] = ["entrada→tela média", "entrada→tela p99"];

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
    /// o CSV do PresentMon em QPC com os quadros do simulador e aplica a
    /// trava de validade; senão, lê o CSV em milissegundos (capturas de jogo
    /// e execuções antigas).
    pub fn de_arquivo(arquivo: &Path) -> Result<Self, String> {
        Self::de_arquivo_com(arquivo, &Trava::default())
    }

    /// [`Sessao::de_arquivo`] com o Hz do começo e do fim (trava 5).
    pub fn de_arquivo_com(arquivo: &Path, trava: &Trava) -> Result<Self, String> {
        let rotulo = rotulo_do_arquivo(arquivo);
        let texto = std::fs::read_to_string(arquivo).map_err(|e| e.to_string())?;
        let json = std::fs::read_to_string(arquivo.with_extension("json")).ok();
        let quadros_txt = std::fs::read_to_string(arquivo.with_extension("quadros")).ok();
        if let (Some(json), Some(q)) = (&json, &quadros_txt) {
            let r = quadros::Resumo::de_json(json)?;
            let linhas = quadros::ler_csv(&texto, r.qpc_freq)?;
            let q = quadros::ler_quadros(q)?;
            return Self::de_simulador(&rotulo, &linhas, &q, &r, trava);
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
        trava: &Trava,
    ) -> Result<Self, String> {
        let m = quadros::medir(linhas, q, r)?;
        quadros::validar(&m, r, trava)?;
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

/// Resumo do simulador e medida bruta de uma sessão (para o `checar`), sem a
/// trava: `Err` só se os arquivos faltam ou a junção falhou.
pub fn diagnostico(csv: &Path) -> Result<(quadros::Resumo, quadros::Medida), String> {
    let ler = |ext: &str| {
        let p = csv.with_extension(ext);
        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let r = quadros::Resumo::de_json(&ler("json")?)?;
    let linhas = quadros::ler_csv(&ler("csv")?, r.qpc_freq)?;
    let q = quadros::ler_quadros(&ler("quadros")?)?;
    Ok((r.clone(), quadros::medir(&linhas, &q, &r)?))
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

impl Grupo {
    /// Nome no `meta.json` (máscara).
    pub fn chave(self) -> &'static str {
        match self {
            Grupo::Estabilidade => "estabilidade",
            Grupo::Latencia => "latencia",
            Grupo::Fps => "fps",
            Grupo::Informativa => "informativa",
        }
    }

    pub fn de_chave(s: &str) -> Option<Self> {
        [
            Grupo::Estabilidade,
            Grupo::Latencia,
            Grupo::Fps,
            Grupo::Informativa,
        ]
        .into_iter()
        .find(|g| g.chave() == s)
    }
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

/// Uma sessão recusada: renomeada pela trava (motivo em `recusadas.txt`) ou
/// ilegível na leitura (execuções antigas).
#[derive(Debug, Clone, PartialEq)]
pub struct Recusada {
    /// Nome da sessão (`base-3`).
    pub sessao: String,
    pub rotulo: String,
    pub motivo: String,
}

/// Sessões válidas de uma pasta, por rótulo, e as recusadas.
#[derive(Debug, Clone, Default)]
pub struct Leitura {
    pub grupos: BTreeMap<String, Vec<Sessao>>,
    pub recusadas: Vec<Recusada>,
}

fn arquivos_da_pasta(pasta: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .map_err(|e| format!("{}: {e}", pasta.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    v.sort();
    Ok(v)
}

fn nome_sem_extensao(p: &Path) -> String {
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Motivos de `recusadas.txt`, por sessão.
fn motivos(pasta: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(pasta.join(RECUSADAS))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(s, m)| (s.trim().to_owned(), m.trim().to_owned()))
        .collect()
}

/// Lê uma pasta de sessões: as válidas por rótulo e as recusadas (as
/// renomeadas pela trava, as ilegíveis e as sem CSV do PresentMon).
pub fn ler(pasta: &Path) -> Result<Leitura, String> {
    let mut l = Leitura::default();
    if !pasta.is_dir() {
        return Ok(l);
    }
    let arquivos = arquivos_da_pasta(pasta)?;
    let motivos = motivos(pasta);
    let mut vistas = BTreeSet::new();
    for a in &arquivos {
        let nome = nome_sem_extensao(a);
        let ext = a.extension().and_then(|x| x.to_str()).unwrap_or_default();
        if let Some(sessao) = nome.strip_suffix(MARCA_RECUSADA) {
            if vistas.insert(sessao.to_owned()) {
                l.recusadas.push(Recusada {
                    sessao: sessao.to_owned(),
                    rotulo: rotulo_da_sessao(sessao),
                    motivo: motivos
                        .get(sessao)
                        .cloned()
                        .unwrap_or_else(|| "motivo não registrado".into()),
                });
            }
            continue;
        }
        match ext {
            "csv" => match Sessao::de_arquivo(a) {
                Ok(s) => l.grupos.entry(s.rotulo.clone()).or_default().push(s),
                Err(e) => l.recusadas.push(Recusada {
                    sessao: nome.clone(),
                    rotulo: rotulo_da_sessao(&nome),
                    motivo: e,
                }),
            },
            // Resumo de sessão (`<rótulo>-<n>.json`) sem o CSV: o PresentMon
            // não gravou. Outros JSON da pasta (decisões, originais) não são
            // sessões.
            "json" if eh_sessao(&nome) && !a.with_extension("csv").exists() => {
                l.recusadas.push(Recusada {
                    sessao: nome.clone(),
                    rotulo: rotulo_da_sessao(&nome),
                    motivo: "o PresentMon não gravou a sessão".into(),
                })
            }
            _ => {}
        }
    }
    l.recusadas.sort_by(|a, b| a.sessao.cmp(&b.sessao));
    Ok(l)
}

/// O nome é de uma sessão (`<rótulo>-<n>`)?
fn eh_sessao(nome: &str) -> bool {
    nome.rsplit_once('-').is_some_and(|(r, n)| {
        !r.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
    })
}

/// `base-3` → `base`.
fn rotulo_da_sessao(s: &str) -> String {
    s.rsplit_once('-')
        .map(|(r, _)| r.to_owned())
        .unwrap_or_default()
}

/// Sessões válidas da pasta, agrupadas por rótulo.
pub fn sessoes(pasta: &Path) -> Result<BTreeMap<String, Vec<Sessao>>, String> {
    Ok(ler(pasta)?.grupos)
}

/// Recusa uma sessão: `<sessão>.{csv,json,quadros}` viram
/// `<sessão>.recusada.*` e o motivo vai para `recusadas.txt` da pasta.
pub fn recusar(arquivo: &Path, motivo: &str) -> Result<(), String> {
    use std::io::Write;
    let pasta = arquivo.parent().unwrap_or(Path::new("."));
    let sessao = nome_sem_extensao(arquivo);
    for ext in ["csv", "json", "quadros"] {
        let de = pasta.join(format!("{sessao}.{ext}"));
        if de.exists() {
            let para = pasta.join(format!("{sessao}{MARCA_RECUSADA}.{ext}"));
            std::fs::rename(&de, &para).map_err(|e| format!("{}: {e}", de.display()))?;
        }
    }
    let linha = motivo.replace(['\n', '\r', '\t'], " ");
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(pasta.join(RECUSADAS))
        .and_then(|mut f| writeln!(f, "{sessao}\t{linha}"))
        .map_err(|e| format!("{RECUSADAS}: {e}"))
}

/// Uma sessão `<rótulo>-<n>` ainda não usada (nem recusada) na pasta.
pub fn proxima_sessao(pasta: &Path, rotulo: &str) -> PathBuf {
    (1..)
        .map(|i| pasta.join(format!("{rotulo}-{i}.csv")))
        .find(|p| {
            !p.with_extension("json").exists()
                && !pasta
                    .join(format!("{}{MARCA_RECUSADA}.json", nome_sem_extensao(p)))
                    .exists()
        })
        .expect("sempre há um número livre")
}

/// Métricas em que o candidato ficou melhor, com o delta da mediana, fora
/// dos grupos `fora` (máscara).
pub fn melhoras(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> Vec<(&'static str, f64)> {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa && !fora.contains(g))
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
    /// Saiu da agenda no corte: em 2 contra 2 já não podia mudar nada.
    Cortado,
    /// Derrubou ou travou o simulador: saiu da execução (M16).
    Instavel,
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
            Efeito::Cortado => f.write_str("sem chance de mudar (corte em 2 contra 2)"),
            Efeito::Instavel => f.write_str("instável (derrubou ou travou o simulador)"),
        }
    }
}

/// Efeito do candidato contra a base, com `alfa` como limiar da melhora e
/// sem os grupos `fora` (máscara da API): eles não decidem, não bloqueiam e
/// não contam como piora protegida.
pub fn efeito_mascarado(base: &[Sessao], cand: &[Sessao], alfa: f64, fora: &[Grupo]) -> Efeito {
    if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        return Efeito::Insuficiente;
    }
    // Por grupo: (alguma melhor, alguma pior).
    let mut por_grupo: BTreeMap<Grupo, (bool, bool)> = BTreeMap::new();
    for (_, f, maior_melhor, g) in METRICAS {
        if g == Grupo::Informativa || fora.contains(&g) {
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

/// Efeito do candidato contra a base, com o limiar da descoberta e sem
/// máscara (nos testes).
#[cfg(test)]
pub fn efeito(base: &[Sessao], cand: &[Sessao]) -> Efeito {
    efeito_mascarado(base, cand, ALFA_DESCOBERTA, &[])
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

/// Decisão juntando os estratos. Um estrato cortado ou insuficiente não
/// mostrou piora, mas também não a descartou: junto de uma melhora noutro
/// estrato o candidato fica insuficiente (PRD §6.1), e é preciso completar
/// aquele estrato. Quem derrubou o simulador sai.
pub fn decisao(efeitos: &[Efeito]) -> Decisao {
    if efeitos.contains(&Efeito::Instavel) {
        return Decisao::Descartar;
    }
    let incompleto = efeitos
        .iter()
        .any(|e| matches!(e, Efeito::Cortado | Efeito::Insuficiente));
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
    let misto = validos.iter().any(|e| matches!(e, Efeito::Misto(_)));
    if misto || ((melhora || pendente) && piora) {
        Decisao::Consultar
    } else if pendente || (melhora && incompleto) {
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

/// Máscara do `meta.json` de uma execução: `[{"api", "grupo"}]`.
pub fn mascara_do_meta(meta: &serde_json::Value) -> Vec<(String, Grupo)> {
    meta.get("mascara")
        .and_then(|m| m.as_array())
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some((
                x.get("api")?.as_str()?.to_owned(),
                Grupo::de_chave(x.get("grupo")?.as_str()?)?,
            ))
        })
        .collect()
}

/// Máscara em JSON, para o `meta.json`.
pub fn mascara_json(m: &[(&str, Grupo)]) -> serde_json::Value {
    m.iter()
        .map(|(api, g)| serde_json::json!({"api": api, "grupo": g.chave()}))
        .collect()
}

/// Grupos mascarados numa API.
pub fn fora_na_api(mascara: &[(String, Grupo)], api: &str) -> Vec<Grupo> {
    mascara
        .iter()
        .filter(|(a, _)| a == api)
        .map(|(_, g)| *g)
        .collect()
}

pub fn ler_meta(pasta: &Path) -> Option<serde_json::Value> {
    std::fs::read(pasta.join("meta.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

/// Linhas `<chave>\t<motivo>` de um arquivo da execução.
fn com_motivo(arquivo: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(arquivo)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| match l.split_once('\t') {
            Some((k, m)) => (k.trim().to_owned(), m.trim().to_owned()),
            None => (l.trim().to_owned(), String::new()),
        })
        .collect()
}

/// Candidatos instáveis de uma execução: `<cenário>/<api>/<candidato>` →
/// motivo.
pub fn instaveis(pasta: &Path) -> BTreeMap<String, String> {
    com_motivo(&pasta.join(INSTAVEIS))
}

/// Efeito final de cada candidato em cada estrato de uma execução, com a
/// máscara do `meta.json` dela: candidato → [(cenário/api, efeito)].
pub fn efeitos(pasta: &Path) -> Result<BTreeMap<String, Vec<(String, Efeito)>>, String> {
    let mut efeitos: BTreeMap<String, Vec<(String, Efeito)>> = BTreeMap::new();
    let mascara = ler_meta(pasta)
        .map(|m| mascara_do_meta(&m))
        .unwrap_or_default();
    let cortados = std::fs::read_to_string(pasta.join(CORTADOS)).unwrap_or_default();
    let cortado = |estrato: &str, c: &str| {
        cortados
            .lines()
            .any(|l| l.trim() == format!("{estrato}/{c}"))
    };
    // Instável num estrato: instável na execução inteira (saiu dela).
    let instaveis = instaveis(pasta);
    let mut instavel: BTreeSet<String> = BTreeSet::new();
    for chave in instaveis.keys() {
        if let Some((estrato, c)) = chave.rsplit_once('/') {
            instavel.insert(c.to_owned());
            efeitos
                .entry(c.to_owned())
                .or_default()
                .push((estrato.to_owned(), Efeito::Instavel));
        }
    }
    let vazio = Vec::new();
    for (cenario, api, p) in pastas_estratos(pasta) {
        let fora = fora_na_api(&mascara, &api);
        let l = ler(&p)?;
        // Base ou candidato com todas as sessões recusadas: o estrato fica
        // insuficiente (não some da decisão).
        let base = l.grupos.get("base").unwrap_or(&vazio);
        let mut rotulos: BTreeSet<&str> = l.grupos.keys().map(String::as_str).collect();
        rotulos.extend(l.recusadas.iter().map(|r| r.rotulo.as_str()));
        rotulos.remove("base");
        rotulos.remove("");
        let conf = sessoes(&p.join(CONFIRMACAO))?;
        for rotulo in rotulos {
            let cand = l.grupos.get(rotulo).unwrap_or(&vazio);
            if instavel.contains(rotulo) {
                continue;
            }
            let estrato = format!("{cenario}/{api}");
            if cortado(&estrato, rotulo) {
                efeitos
                    .entry(rotulo.to_owned())
                    .or_default()
                    .push((estrato, Efeito::Cortado));
                continue;
            }
            let descoberta = efeito_mascarado(base, cand, ALFA_DESCOBERTA, &fora);
            let confirmacao = match (conf.get("base"), conf.get(rotulo)) {
                (Some(b), Some(c)) => Some(efeito_mascarado(b, c, ALFA_CONFIRMA, &fora)),
                _ => None,
            };
            efeitos.entry(rotulo.to_owned()).or_default().push((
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

/// Instruções para tirar um candidato de "insuficiente": completar o estrato
/// cortado ou com poucas sessões válidas e confirmar a melhora pendente
/// (PRD §6.1).
pub fn completar(candidato: &str, por_estrato: &[(String, Efeito)], sim: Simulador) -> Vec<String> {
    let sim = match sim {
        Simulador::NvtSim => String::new(),
        s => format!(" --sim {}", s.opcao()),
    };
    por_estrato
        .iter()
        .filter_map(|(estrato, e)| {
            let api = estrato.rsplit('/').next()?;
            let (o_que, extra) = match e {
                Efeito::Cortado => ("completar", " --sem-corte"),
                Efeito::Insuficiente => ("completar", ""),
                Efeito::Pendente(_) => ("confirmar", ""),
                _ => return None,
            };
            Some(format!(
                "{o_que} {estrato}: `nvt-medir auto {candidato}{extra} --apis {api}{sim}`"
            ))
        })
        .collect()
}

/// Entrada→tela (média e p99) do candidato contra a base, com o critério de
/// piora (≥ 1 %, p ≤ 1/20).
fn controle_metricas(base: &[Sessao], cand: &[Sessao]) -> Vec<(&'static str, f64, Veredito)> {
    METRICAS
        .iter()
        .filter(|(n, ..)| METRICAS_CONTROLE.contains(n))
        .filter_map(|(n, f, maior_melhor, _)| {
            let b: Vec<f64> = base.iter().filter_map(f).collect();
            let c: Vec<f64> = cand.iter().filter_map(f).collect();
            if b.is_empty() || c.is_empty() {
                return None;
            }
            let (d, v) = comparar_com(&b, &c, *maior_melhor, ALFA_DANO);
            Some((*n, d, v))
        })
        .collect()
}

/// Sessões de base e candidato.
pub type Par<'a> = (&'a [Sessao], &'a [Sessao]);

/// O controle positivo passa numa API (PRD §6.3)? Entrada→tela média ou p99
/// `Pior` (≥ 1 %, p ≤ 1/20) na descoberta **e** na confirmação; CPU→tela,
/// estabilidade e misto não contam.
pub fn controle_positivo(descoberta: Par<'_>, confirmacao: Option<Par<'_>>) -> bool {
    let pior = |(b, c): Par<'_>| {
        controle_metricas(b, c)
            .iter()
            .any(|(_, _, v)| *v == Veredito::Pior)
    };
    pior(descoberta) && confirmacao.is_some_and(pior)
}

fn texto_controle(estratos: &[(String, String, PathBuf)]) -> Result<String, String> {
    use std::fmt::Write;
    let mut t = format!(
        "══ controle positivo: `{CONTROLE_LATENCIA}` (entrada→tela pior ≥ {DANO_MINIMO} %, p ≤ 1/20, na descoberta e na confirmação) ══\n"
    );
    let detalhe = |x: Option<Par<'_>>| match x {
        None => "sem sessões".to_owned(),
        Some((b, c)) => controle_metricas(b, c)
            .iter()
            .map(|(n, d, v)| format!("{n} {d:+.2}% {v:?}"))
            .collect::<Vec<_>>()
            .join(", "),
    };
    let mut algum = false;
    for (cenario, api, p) in estratos {
        let g = sessoes(p)?;
        let conf = sessoes(&p.join(CONFIRMACAO))?;
        let (Some(b), Some(c)) = (g.get("base"), g.get(CONTROLE_LATENCIA)) else {
            continue;
        };
        algum = true;
        let cf = match (conf.get("base"), conf.get(CONTROLE_LATENCIA)) {
            (Some(x), Some(y)) => Some((x.as_slice(), y.as_slice())),
            _ => None,
        };
        let passou = controle_positivo((b, c), cf);
        let _ = writeln!(
            t,
            "{api} ({cenario}/{api}): {} · descoberta: {} · confirmação: {}",
            if passou { "PASSOU" } else { "NÃO PASSOU" },
            detalhe(Some((b, c))),
            detalhe(cf)
        );
    }
    if !algum {
        let _ = writeln!(t, "o controle não rodou nesta execução.");
    }
    let _ = writeln!(
        t,
        "API que não passou: o grupo latência sai das decisões dela (MASCARA_BEVY em sim.rs, fase B5)."
    );
    Ok(t)
}

/// Resultado da validação cumulativa (PRD §6.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Validacao {
    Aceito,
    Recusado(String),
    /// Menos de `MIN_SESSOES` válidas de um lado: refazer.
    Insuficiente(String),
}

impl std::fmt::Display for Validacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Validacao::Aceito => f.write_str("ACEITO"),
            Validacao::Recusado(m) => write!(f, "RECUSADO ({m})"),
            Validacao::Insuficiente(m) => write!(f, "INSUFICIENTE ({m}): refazer"),
        }
    }
}

/// Um estrato da validação cumulativa: ≥ 4 válidas de cada lado e nem piora
/// nem misto na descoberta e, se houver, na confirmação.
pub fn validacao_estrato(
    base: &[Sessao],
    cand: &[Sessao],
    confirmacao: Option<Par<'_>>,
    fora: &[Grupo],
) -> Validacao {
    if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        return Validacao::Insuficiente(format!(
            "{} × {} sessões válidas; mínimo {MIN_SESSOES} de cada",
            cand.len(),
            base.len()
        ));
    }
    let ruim = |e: Efeito| matches!(e, Efeito::Piora(_) | Efeito::Misto(_));
    let d = efeito_mascarado(base, cand, ALFA_DESCOBERTA, fora);
    if ruim(d) {
        return Validacao::Recusado(format!("descoberta: {d}"));
    }
    if let Some((b, c)) = confirmacao {
        let e = efeito_mascarado(b, c, ALFA_CONFIRMA, fora);
        if ruim(e) {
            return Validacao::Recusado(format!("confirmação: {e}"));
        }
    }
    Validacao::Aceito
}

/// Validação de todos os estratos: recusado se algum foi; senão insuficiente
/// se algum foi; senão aceito.
pub fn validacao(estratos: &[Validacao]) -> Validacao {
    let achar = |f: fn(&Validacao) -> bool| estratos.iter().find(|v| f(v)).cloned();
    achar(|v| matches!(v, Validacao::Recusado(_)))
        .or_else(|| achar(|v| matches!(v, Validacao::Insuficiente(_))))
        .unwrap_or(if estratos.is_empty() {
            Validacao::Insuficiente("nenhum estrato".into())
        } else {
            Validacao::Aceito
        })
}

/// Relatório de uma execução: por cenário e API, quando houver subpastas,
/// com a decisão de cada candidato no fim; senão, a pasta como uma sessão
/// só (captura manual).
pub fn texto(pasta: &Path) -> Result<String, String> {
    use std::fmt::Write;
    let estratos = pastas_estratos(pasta);
    if estratos.is_empty() {
        return texto_pasta(pasta, &[]);
    }
    let meta = ler_meta(pasta).unwrap_or_default();
    let mascara = mascara_do_meta(&meta);
    let sim = Simulador::do_meta(&meta).unwrap_or_default();
    let mut t = String::new();
    for (cenario, api, p) in &estratos {
        let fora = fora_na_api(&mascara, api);
        let _ = writeln!(t, "══ {cenario} · {api} ══");
        if !fora.is_empty() {
            let nomes: Vec<&str> = fora.iter().map(nome_grupo).collect();
            let _ = writeln!(
                t,
                "máscara: {} fora das decisões nesta API",
                nomes.join(", ")
            );
        }
        t.push_str(&texto_pasta(p, &fora)?);
        let conf = p.join(CONFIRMACAO);
        if conf.is_dir() {
            let _ = writeln!(t, "\n── confirmação (sessões novas) ──");
            t.push_str(&texto_pasta(&conf, &fora)?);
        }
        t.push('\n');
    }
    if meta.get("controle").and_then(|v| v.as_bool()) == Some(true) {
        t.push_str(&texto_controle(&estratos)?);
        t.push('\n');
    }
    let _ = writeln!(
        t,
        "══ decisão (estabilidade > latência > FPS; teste U exato, p ≤ 1/70 e confirmação) ══"
    );
    let instaveis = instaveis(pasta);
    for (rotulo, por_estrato) in &efeitos(pasta)? {
        let lista: Vec<String> = por_estrato
            .iter()
            .map(|(a, e)| format!("{a}: {e}"))
            .collect();
        let e: Vec<Efeito> = por_estrato.iter().map(|(_, e)| *e).collect();
        let d = decisao(&e);
        let _ = writeln!(
            t,
            "{rotulo:<30} {}\n{:<30} → {}",
            lista.join(" · "),
            "",
            texto_decisao(d, crate::candidatos::rejulga(rotulo))
        );
        for (chave, motivo) in instaveis
            .iter()
            .filter(|(k, _)| k.rsplit('/').next() == Some(rotulo.as_str()))
        {
            let _ = writeln!(t, "{:<30}   instável em {chave}: {motivo}", "");
        }
        if d == Decisao::Insuficiente {
            for l in completar(rotulo, por_estrato, sim) {
                let _ = writeln!(t, "{:<30}   {l}", "");
            }
        }
    }
    Ok(t)
}

/// Relatório de uma pasta: sessões, recusadas e cada rótulo contra `base`
/// (sem os grupos `fora`, a máscara da API).
fn texto_pasta(pasta: &Path, fora: &[Grupo]) -> Result<String, String> {
    use std::fmt::Write;
    let l = ler(pasta)?;
    let grupos = &l.grupos;
    let mut t = String::new();
    for s in grupos.values().flatten() {
        let _ = writeln!(t, "{}", s.linha());
    }
    let recusadas_de = |r: &str| l.recusadas.iter().filter(|x| x.rotulo == r).count();
    if !l.recusadas.is_empty() {
        let n = l.recusadas.len();
        let mut por_rotulo: BTreeMap<&str, usize> = BTreeMap::new();
        for r in &l.recusadas {
            *por_rotulo.entry(r.rotulo.as_str()).or_default() += 1;
        }
        let lista: Vec<String> = por_rotulo.iter().map(|(r, n)| format!("{r} {n}")).collect();
        let _ = writeln!(
            t,
            "{n} {} ({}):",
            if n == 1 {
                "sessão recusada"
            } else {
                "sessões recusadas"
            },
            lista.join(", ")
        );
        for r in &l.recusadas {
            let _ = writeln!(t, "  {}: {}", r.sessao, r.motivo);
        }
    }
    let Some(base) = grupos.get("base") else {
        let _ = writeln!(t, "\nsem sessões “base” válidas para comparar.");
        return Ok(t);
    };
    for (rotulo, cand) in grupos.iter().filter(|(r, _)| *r != "base") {
        let _ = writeln!(
            t,
            "\n{rotulo} contra base ({} × {} sessões válidas; recusadas {} × {})",
            cand.len(),
            base.len(),
            recusadas_de(rotulo),
            recusadas_de("base")
        );
        if cand.len() < MIN_SESSOES || base.len() < MIN_SESSOES {
            let _ = writeln!(t, "  poucas sessões: são {MIN_SESSOES} de cada, no mínimo.");
        }
        for l in comparacao(base, cand) {
            let _ = writeln!(t, "{l}");
        }
        let _ = writeln!(
            t,
            "  → {}",
            efeito_mascarado(base, cand, ALFA_DESCOBERTA, fora)
        );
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

    /// Grava uma sessão do simulador (`<nome>.csv`, `.quadros` e `.json`)
    /// com 500 quadros de 4 ms.
    fn gravar_sessao(dir: &Path, nome: &str) -> PathBuf {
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
        let arq = dir.join(format!("{nome}.csv"));
        std::fs::write(&arq, csv).unwrap();
        std::fs::write(arq.with_extension("quadros"), q).unwrap();
        std::fs::write(
            arq.with_extension("json"),
            format!(
                r#"{{"pid":1,"qpc_freq":10000000,"qpc_t0":1000000,"qpc_fim":{},"inicio_ms":3.0}}"#,
                1_000_000 + 500 * 4 * ms
            ),
        )
        .unwrap();
        arq
    }

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nvt-medir-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn recusadas_contadas() {
        let dir = pasta_de_teste("recusadas");
        for i in 1..=5 {
            gravar_sessao(&dir, &format!("base-{i}"));
        }
        recusar(&dir.join("base-5.csv"), "V-Sync: só 90,0% das linhas").unwrap();
        // Sessão cujo CSV não chegou: recusada também.
        std::fs::write(dir.join("base-6.json"), "{}").unwrap();
        recusar(&dir.join("base-6.csv"), "o PresentMon não gravou a sessão").unwrap();
        // JSON que não é sessão (decisões, originais) não conta.
        std::fs::write(dir.join("decisoes-bevy.json"), "{}").unwrap();
        std::fs::write(dir.join("originais.json"), "{}").unwrap();
        let l = ler(&dir).unwrap();
        assert_eq!(l.grupos["base"].len(), 4);
        assert_eq!(l.recusadas.len(), 2);
        assert_eq!(l.recusadas[0].sessao, "base-5");
        assert_eq!(l.recusadas[0].rotulo, "base");
        assert!(l.recusadas[0].motivo.starts_with("V-Sync"));
        assert!(dir.join("base-5.recusada.csv").exists());
        assert!(dir.join("base-5.recusada.quadros").exists());
        // O número da recusada não volta a ser usado.
        assert_eq!(proxima_sessao(&dir, "base"), dir.join("base-7.csv"));
        assert_eq!(proxima_sessao(&dir, "x"), dir.join("x-1.csv"));
        // Sem a sessão sem CSV, o texto conta só a da trava.
        std::fs::remove_file(dir.join("base-6.recusada.json")).unwrap();
        let t = texto(&dir).unwrap();
        assert!(t.contains("1 sessão recusada"), "{t}");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(t.contains("base-5: V-Sync"), "{t}");
    }

    #[test]
    fn todas_recusadas_viram_insuficiente() {
        let exec = pasta_de_teste("todas-recusadas");
        let (dx12, vulkan) = (exec.join("livre/dx12"), exec.join("livre/vulkan"));
        std::fs::create_dir_all(&dx12).unwrap();
        std::fs::create_dir_all(&vulkan).unwrap();
        for i in 1..=4 {
            gravar_sessao(&dx12, &format!("base-{i}"));
            gravar_sessao(&vulkan, &format!("base-{i}"));
            gravar_sessao(&vulkan, &format!("x-{i}"));
            let a = gravar_sessao(&dx12, &format!("x-{i}"));
            recusar(&a, "sem tearing").unwrap();
        }
        let e = efeitos(&exec).unwrap();
        let _ = std::fs::remove_dir_all(&exec);
        assert_eq!(
            e["x"],
            [
                ("livre/dx12".to_owned(), Efeito::Insuficiente),
                ("livre/vulkan".to_owned(), Efeito::Neutro),
            ]
        );
        // A piora em DX12 não foi descartada: com melhora noutra API, não
        // promove.
        assert_eq!(
            decisao(&[Efeito::Insuficiente, Efeito::Melhora(Grupo::Fps)]),
            Decisao::Insuficiente
        );
    }

    #[test]
    fn sessao_do_simulador_pelos_arquivos() {
        let dir = pasta_de_teste("sim");
        let arq = gravar_sessao(&dir, "base-1");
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
    }

    #[test]
    fn cortado_com_melhora_e_insuficiente() {
        use Efeito::*;
        let e = Grupo::Estabilidade;
        assert_eq!(decisao(&[Cortado, Melhora(e)]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Cortado, Pendente(e)]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Cortado, Neutro]), Decisao::SemEfeito);
        assert_eq!(decisao(&[Cortado, Piora(e)]), Decisao::Descartar);
        // Estrato com poucas sessões válidas (recusadas) também não descarta
        // a piora ali.
        assert_eq!(decisao(&[Insuficiente, Melhora(e)]), Decisao::Insuficiente);
        assert_eq!(decisao(&[Insuficiente, Neutro]), Decisao::SemEfeito);
        // Melhora e piora continuam indo para decisão humana.
        assert_eq!(
            decisao(&[Cortado, Melhora(e), Piora(Grupo::Fps)]),
            Decisao::Consultar
        );
        let por_estrato = vec![
            ("livre/dx12".to_owned(), Cortado),
            ("livre/vulkan".to_owned(), Melhora(e)),
            ("jogo/vulkan".to_owned(), Pendente(e)),
        ];
        let c = completar("x", &por_estrato, Simulador::Bevy);
        assert_eq!(
            c,
            [
                "completar livre/dx12: `nvt-medir auto x --sem-corte --apis dx12 --sim bevy`",
                "confirmar jogo/vulkan: `nvt-medir auto x --apis vulkan --sim bevy`",
            ]
        );
    }

    #[test]
    fn instavel_sai() {
        use Efeito::*;
        let e = Grupo::Estabilidade;
        assert_eq!(decisao(&[Instavel, Melhora(e)]), Decisao::Descartar);
        assert_eq!(decisao(&[Instavel]), Decisao::Descartar);
    }

    #[test]
    fn mascara_tira_o_grupo() {
        let base = quatro(|d| sessao(10.0 + d, 5.0, 200.0, 8.0 + d));
        // CPU→tela pior.
        let cand = quatro(|d| sessao(10.0 + d, 5.0, 200.0, 12.0 + d));
        assert_eq!(efeito(&base, &cand), Efeito::Piora(Grupo::Latencia));
        let fora = [Grupo::Latencia];
        assert_eq!(
            efeito_mascarado(&base, &cand, ALFA_DESCOBERTA, &fora),
            Efeito::Neutro
        );
        // Estabilidade pior continua piora; latência mascarada não pesa.
        let cand = quatro(|d| sessao(13.0 + d, 5.0, 200.0, 12.0 + d));
        assert_eq!(
            efeito_mascarado(&base, &cand, ALFA_DESCOBERTA, &fora),
            Efeito::Piora(Grupo::Estabilidade)
        );
        // Melhora de estabilidade com latência pior mascarada: melhora.
        let cand = quatro(|d| sessao(7.0 + d, 5.0, 200.0, 12.0 + d));
        assert_eq!(efeito(&base, &cand), Efeito::Misto(Grupo::Estabilidade));
        assert_eq!(
            efeito_mascarado(&base, &cand, ALFA_DESCOBERTA, &fora),
            Efeito::Melhora(Grupo::Estabilidade)
        );
        // Do meta.json.
        let meta = serde_json::json!({
            "mascara": mascara_json(&[("dx12", Grupo::Latencia)])
        });
        let m = mascara_do_meta(&meta);
        assert_eq!(fora_na_api(&m, "dx12"), [Grupo::Latencia]);
        assert!(fora_na_api(&m, "vulkan").is_empty());
    }

    fn lat(entrada: f64, tela: f64, ft_p99: f64) -> Sessao {
        Sessao {
            entrada_tela_media: Some(entrada),
            entrada_tela_p99: Some(entrada * 2.0),
            ..sessao(10.0, ft_p99, 200.0, tela)
        }
    }

    #[test]
    fn controle_positivo_por_api() {
        let base = quatro(|d| lat(10.0 + d / 10.0, 8.0, 5.0));
        let pior = quatro(|d| lat(10.5 + d / 10.0, 8.0, 5.0));
        fn par<'a>(b: &'a [Sessao], c: &'a [Sessao]) -> Par<'a> {
            (b, c)
        }
        // +5 % na descoberta e na confirmação: passou.
        assert!(controle_positivo(
            par(&base, &pior),
            Some(par(&base, &pior))
        ));
        // Só na descoberta.
        assert!(!controle_positivo(par(&base, &pior), None));
        assert!(!controle_positivo(
            par(&base, &pior),
            Some(par(&base, &base))
        ));
        // Δ 0,5 %, faixas separadas: abaixo da piora mínima.
        let pouco = quatro(|d| lat(10.05 + d / 10.0, 8.0, 5.0));
        assert!(!controle_positivo(
            par(&base, &pouco),
            Some(par(&base, &pouco))
        ));
        // Só frametime p99 pior.
        let ft = quatro(|d| lat(10.0 + d / 10.0, 8.0, 6.0 + d));
        assert!(!controle_positivo(par(&base, &ft), Some(par(&base, &ft))));
        // Só CPU→tela pior.
        let cpu = quatro(|d| lat(10.0 + d / 10.0, 12.0 + d, 5.0));
        assert!(!controle_positivo(par(&base, &cpu), Some(par(&base, &cpu))));
    }

    #[test]
    fn validacao_cumulativa() {
        let base = quatro(|d| sessao(10.0 + d, 5.0 + d, 200.0, 8.0));
        let neutro = quatro(|d| sessao(10.0 + d, 5.0 + d, 200.0, 8.0));
        let melhor = quatro(|d| sessao(7.0 + d, 5.0 + d, 200.0, 8.0));
        let misto = quatro(|d| sessao(7.0 + d, 6.0 + d, 200.0, 8.0));
        let tres = &base[..3];
        assert!(matches!(
            validacao_estrato(tres, &neutro, None, &[]),
            Validacao::Insuficiente(_)
        ));
        assert!(matches!(
            validacao_estrato(&base, &misto, None, &[]),
            Validacao::Recusado(_)
        ));
        assert_eq!(
            validacao_estrato(&base, &neutro, None, &[]),
            Validacao::Aceito
        );
        assert_eq!(
            validacao_estrato(&base, &melhor, None, &[]),
            Validacao::Aceito
        );
        // Confirmação com piora recusa.
        assert!(matches!(
            validacao_estrato(&base, &melhor, Some((&base, &misto)), &[]),
            Validacao::Recusado(_)
        ));
        let todos = |v: &[Validacao]| validacao(v);
        assert_eq!(
            todos(&[Validacao::Aceito, Validacao::Aceito]),
            Validacao::Aceito
        );
        assert!(matches!(
            todos(&[Validacao::Aceito, Validacao::Insuficiente("x".into())]),
            Validacao::Insuficiente(_)
        ));
        assert!(matches!(
            todos(&[
                Validacao::Insuficiente("x".into()),
                Validacao::Recusado("y".into())
            ]),
            Validacao::Recusado(_)
        ));
        assert!(matches!(todos(&[]), Validacao::Insuficiente(_)));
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

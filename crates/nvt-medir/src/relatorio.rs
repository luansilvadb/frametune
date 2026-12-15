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
//!
//! **Rodada limítrofe** (PRD §6.6). Um caminho a mais, nunca um afrouxamento
//! do normal: o piso geral ([`GANHO_MINIMO`], p ≤ 1/70 em 4 contra 4 e
//! confirmação) e o critério de piora ficam iguais. Descoberta neutra (ou só
//! com FPS pior), sem piora de estabilidade nem de latência, com uma métrica de
//! ganho entre 1 % e 2 % e todas as sessões na mesma direção ([`limitrofe`])
//! ganha uma rodada extra de [`SESSOES_LIMITROFE`] contra
//! [`SESSOES_LIMITROFE`] sessões novas (`limitrofe/`) e, se melhorar
//! ≥ [`GANHO_MINIMO_LIMITROFE`] com p ≤ 1/70, uma confirmação do mesmo tamanho
//! (`limitrofe-confirmacao/`, p ≤ 1/20, mesmo grupo). Ganho < 1 % ou que não
//! confirma fica em "Tendências", sem regra.
//!
//! **Sem piora.** A régua do projeto tem um segundo caminho de entrada: fonte
//! oficial a favor **mais** medição sem piora. [`SemPiora`] diz, por
//! candidato, se houve piora (`sim`, `não` com a métrica e a API, ou
//! `indeterminado` com o motivo), pela regra de piora acima, sem limiar novo e
//! sem rodada de confirmação. Não muda nenhuma [`Decisao`].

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
/// Ganho mínimo da rodada limítrofe, como fração (1 %). `delta` devolve %,
/// então a comparação é `ganho >= GANHO_MINIMO_LIMITROFE * 100.0`
/// ([`GANHO_MINIMO_LIMITROFE_PCT`]).
pub const GANHO_MINIMO_LIMITROFE: f64 = 0.01;
/// [`GANHO_MINIMO_LIMITROFE`] em %, a unidade de [`delta`], de
/// [`GANHO_MINIMO`] e de [`DANO_MINIMO`].
pub const GANHO_MINIMO_LIMITROFE_PCT: f64 = GANHO_MINIMO_LIMITROFE * 100.0;
/// Sessões de cada lado na rodada limítrofe e na confirmação dela.
pub const SESSOES_LIMITROFE: u32 = 8;
/// Pasta das sessões de confirmação, dentro da pasta de cada API.
pub const CONFIRMACAO: &str = "confirmacao";
/// Pasta da rodada limítrofe, dentro da pasta de cada API (e o valor de
/// `rodada` em `decisoes*.json` de quem entrou por ela).
pub const LIMITROFE: &str = "limitrofe";
/// Pasta da confirmação da rodada limítrofe, dentro da pasta de cada API.
pub const LIMITROFE_CONFIRMACAO: &str = "limitrofe-confirmacao";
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
/// `alfa` como limiar da melhora e `ganho_minimo` (em %, como [`delta`]) como
/// ganho mínimo dela. A piora é sempre a mesma: ≥ [`DANO_MINIMO`] % com
/// p ≤ 1/20.
pub fn comparar_com(
    base: &[f64],
    cand: &[f64],
    maior_melhor: bool,
    alfa: f64,
    ganho_minimo: f64,
) -> (f64, Veredito) {
    let d = delta(base, cand);
    let ganho = if maior_melhor { d } else { -d };
    let v = if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        Veredito::Insuficiente
    } else if ganho >= ganho_minimo && p_melhor(base, cand, maior_melhor) <= alfa {
        Veredito::Melhor
    } else if -ganho >= DANO_MINIMO && p_melhor(base, cand, !maior_melhor) <= ALFA_DANO {
        Veredito::Pior
    } else {
        Veredito::Ruido
    };
    (d, v)
}

/// [`comparar_com`] com o limiar da descoberta e o piso geral.
pub fn comparar(base: &[f64], cand: &[f64], maior_melhor: bool) -> (f64, Veredito) {
    comparar_com(base, cand, maior_melhor, ALFA_DESCOBERTA, GANHO_MINIMO)
}

/// Todas as sessões na mesma direção (PRD §6.6, §11.6): toda sessão do
/// candidato estritamente do lado bom da mediana da base **e** toda sessão da
/// base estritamente do lado ruim da mediana do candidato. Sem mínimo de
/// sessões (o corte usa em 2 contra 2); `false` com um lado vazio.
pub fn mesma_direcao(base: &[f64], cand: &[f64], maior_melhor: bool) -> bool {
    if base.is_empty() || cand.is_empty() {
        return false;
    }
    let (mb, mc) = (mediana(base.to_vec()), mediana(cand.to_vec()));
    let melhor = |a: f64, b: f64| if maior_melhor { a > b } else { a < b };
    cand.iter().all(|&c| melhor(c, mb)) && base.iter().all(|&b| melhor(mc, b))
}

/// Valores de uma métrica nas sessões.
fn valores(s: &[Sessao], f: fn(&Sessao) -> Option<f64>) -> Vec<f64> {
    s.iter().filter_map(f).collect()
}

/// A métrica entra no veredito com a máscara `fora`?
fn no_veredito(g: Grupo, fora: &[Grupo]) -> bool {
    g != Grupo::Informativa && !fora.contains(&g)
}

/// Uma métrica com todas as sessões na mesma direção e ganho abaixo do piso
/// geral (tendência da descoberta).
#[derive(Debug, Clone, PartialEq)]
pub struct Direcao {
    pub metrica: &'static str,
    pub grupo: Grupo,
    /// Δ da mediana, em %.
    pub delta: f64,
    /// Ganho no sentido bom, em %.
    pub ganho: f64,
    /// Valor p do teste U no sentido bom.
    pub p: f64,
}

/// Tendência da descoberta (PRD §6.6): `None` com menos de [`MIN_SESSOES`]
/// válidas de um lado, se o efeito não é `Neutro` nem `Piora(Fps)` ou se
/// alguma métrica de estabilidade ou de latência (fora da máscara) é
/// `Veredito::Pior`; senão, as métricas do veredito fora da máscara com
/// todas as sessões na mesma direção ([`mesma_direcao`]) e ganho entre 0 e o
/// piso geral (< [`GANHO_MINIMO`]), na ordem de prioridade.
pub fn tendencia(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> Option<Vec<Direcao>> {
    if base.len() < MIN_SESSOES || cand.len() < MIN_SESSOES {
        return None;
    }
    let e = efeito_mascarado(base, cand, ALFA_DESCOBERTA, fora);
    if !matches!(e, Efeito::Neutro | Efeito::Piora(Grupo::Fps)) {
        return None;
    }
    let mut v = Vec::new();
    for (nome, f, maior_melhor, g) in METRICAS {
        if !no_veredito(g, fora) {
            continue;
        }
        let (b, c) = (valores(base, f), valores(cand, f));
        if b.len() < MIN_SESSOES || c.len() < MIN_SESSOES {
            continue;
        }
        let (d, veredito) = comparar(&b, &c, maior_melhor);
        // Estabilidade > latência > FPS: só a perda de FPS é aceita.
        if veredito == Veredito::Pior && g != Grupo::Fps {
            return None;
        }
        let ganho = if maior_melhor { d } else { -d };
        if ganho > 0.0 && ganho < GANHO_MINIMO && mesma_direcao(&b, &c, maior_melhor) {
            v.push(Direcao {
                metrica: nome,
                grupo: g,
                delta: d,
                ganho,
                p: p_melhor(&b, &c, maior_melhor),
            });
        }
    }
    Some(v)
}

/// Disparo da rodada limítrofe (PRD §6.6), no fim da descoberta 4 contra 4:
/// o primeiro grupo, na ordem estabilidade > latência > FPS, com métrica da
/// [`tendencia`] de ganho ≥ [`GANHO_MINIMO_LIMITROFE`] (e < [`GANHO_MINIMO`]).
/// Ganho ≥ 2 % sem p ≤ 1/70 continua ruído (PRD §11.7).
pub fn limitrofe(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> Option<Grupo> {
    tendencia(base, cand, fora)?
        .iter()
        .find(|d| d.ganho >= GANHO_MINIMO_LIMITROFE_PCT)
        .map(|d| d.grupo)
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

/// Métricas do grupo `grupo` (fora da máscara) em que o candidato ficou
/// melhor com `alfa` e `ganho_minimo` (em %): nome, Δ da mediana e p.
pub fn melhoras_no_grupo(
    (base, cand): Par<'_>,
    alfa: f64,
    ganho_minimo: f64,
    grupo: Grupo,
    fora: &[Grupo],
) -> Vec<(&'static str, f64, f64)> {
    let mut v = Vec::new();
    for (nome, f, maior_melhor, g) in METRICAS {
        if g != grupo || !no_veredito(g, fora) {
            continue;
        }
        let (b, c) = (valores(base, f), valores(cand, f));
        if b.is_empty() || c.is_empty() {
            continue;
        }
        if let (d, Veredito::Melhor) = comparar_com(&b, &c, maior_melhor, alfa, ganho_minimo) {
            v.push((nome, d, p_melhor(&b, &c, maior_melhor)));
        }
    }
    v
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

/// Linhas de comparação de `cand` contra `base`, uma por métrica, com `alfa`
/// e `ganho_minimo` (em %) como limiares da melhora.
pub fn comparacao(base: &[Sessao], cand: &[Sessao], alfa: f64, ganho_minimo: f64) -> Vec<String> {
    let mut linhas = Vec::new();
    for (nome, f, maior_melhor, _) in METRICAS {
        let b: Vec<f64> = base.iter().filter_map(f).collect();
        let c: Vec<f64> = cand.iter().filter_map(f).collect();
        if b.is_empty() || c.is_empty() {
            continue;
        }
        let (delta, v) = comparar_com(&b, &c, maior_melhor, alfa, ganho_minimo);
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
    /// Tendência de 1–2 % na descoberta (PRD §6.6) cuja rodada extra não foi
    /// concluída (interrupção ou `--sem-limitrofe`).
    Limitrofe(Grupo),
    /// Melhora ≥ 1 % na rodada limítrofe (p ≤ 1/70) repetida na confirmação
    /// dela (p ≤ 1/20), no mesmo grupo: conta como melhora.
    MelhoraLimitrofe(Grupo),
    /// Tendência que a rodada limítrofe não confirmou: conta como neutro.
    Tendencia(Grupo),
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
            Efeito::Limitrofe(x) => write!(
                f,
                "tendência de 1–2 % ({}): rodada limítrofe não concluída",
                nome_grupo(x)
            ),
            Efeito::MelhoraLimitrofe(x) => {
                write!(f, "melhora ({}) pela rodada limítrofe", nome_grupo(x))
            }
            Efeito::Tendencia(x) => write!(
                f,
                "tendência ({}) sem confirmar na rodada limítrofe",
                nome_grupo(x)
            ),
        }
    }
}

/// [`efeito_com`] com o piso geral ([`GANHO_MINIMO`]).
pub fn efeito_mascarado(base: &[Sessao], cand: &[Sessao], alfa: f64, fora: &[Grupo]) -> Efeito {
    efeito_com(base, cand, alfa, GANHO_MINIMO, fora)
}

/// Efeito do candidato contra a base, com `alfa` e `ganho_minimo` (em %) como
/// limiares da melhora e sem os grupos `fora` (máscara da API): eles não
/// decidem, não bloqueiam e não contam como piora protegida. A piora é a de
/// sempre (≥ [`DANO_MINIMO`] %, p ≤ 1/20), qualquer que seja o piso.
pub fn efeito_com(
    base: &[Sessao],
    cand: &[Sessao],
    alfa: f64,
    ganho_minimo: f64,
    fora: &[Grupo],
) -> Efeito {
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
        match comparar_com(&b, &c, maior_melhor, alfa, ganho_minimo).1 {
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

/// Efeito da descoberta para a agenda do `auto`: `Limitrofe(g)` quando a
/// tendência de 1–2 % dispara a rodada extra ([`limitrofe`]); senão,
/// [`efeito_mascarado`] com o limiar da descoberta.
pub fn efeito_descoberta(base: &[Sessao], cand: &[Sessao], fora: &[Grupo]) -> Efeito {
    match limitrofe(base, cand, fora) {
        Some(g) => Efeito::Limitrofe(g),
        None => efeito_mascarado(base, cand, ALFA_DESCOBERTA, fora),
    }
}

/// Efeito final de um estrato cuja descoberta (`Neutro` ou `Piora(Fps)`)
/// disparou a rodada limítrofe no grupo `g` (PRD §6.6): a descoberta só
/// dispara, o resultado sai da `rodada` 8×8 (melhora ≥ 1 %, p ≤ 1/70) e da
/// `confirmacao` 8×8 dela (melhora ≥ 1 %, p ≤ 1/20, mesmo grupo). Rodada ou
/// confirmação ausente ou com poucas sessões = não concluída.
pub fn efeito_limitrofe(
    descoberta: Efeito,
    g: Grupo,
    rodada: Option<Efeito>,
    confirmacao: Option<Efeito>,
) -> Efeito {
    // Sem ganho confirmado: tendência, ou a perda de FPS da descoberta.
    let sem_ganho = |h: Grupo| match descoberta {
        Efeito::Piora(Grupo::Fps) => descoberta,
        _ => Efeito::Tendencia(h),
    };
    match rodada {
        None | Some(Efeito::Insuficiente) => Efeito::Limitrofe(g),
        // Mais sessões = mais evidência; o critério de piora é o de sempre.
        Some(e @ (Efeito::Piora(_) | Efeito::Misto(_))) => e,
        Some(Efeito::Melhora(h)) => match confirmacao {
            None | Some(Efeito::Insuficiente) => Efeito::Limitrofe(g),
            Some(Efeito::Melhora(k)) if k == h => Efeito::MelhoraLimitrofe(h),
            Some(Efeito::Piora(_) | Efeito::Misto(_)) => Efeito::Misto(h),
            Some(_) => sem_ganho(h),
        },
        Some(_) => sem_ganho(g),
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
    /// Tendência de 1–2 % cuja rodada limítrofe não foi concluída (PRD
    /// §6.6): nunca aplicada; refazer o estrato.
    Limitrofe,
    #[default]
    Insuficiente,
}

/// Decisão juntando os estratos. Um estrato cortado ou insuficiente não
/// mostrou piora, mas também não a descartou: junto de uma melhora noutro
/// estrato o candidato fica insuficiente (PRD §6.1), e é preciso completar
/// aquele estrato. Quem derrubou o simulador sai.
///
/// Rodada limítrofe (PRD §6.6): `MelhoraLimitrofe` conta como melhora;
/// `Limitrofe` entra onde entra `Pendente` (consulta com piora noutra API,
/// insuficiente com estrato cortado) e, sem isso, dá [`Decisao::Limitrofe`];
/// `Tendencia` conta como neutro.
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
    let melhora = validos
        .iter()
        .any(|e| matches!(e, Efeito::Melhora(_) | Efeito::MelhoraLimitrofe(_)));
    let pendente = validos.iter().any(|e| matches!(e, Efeito::Pendente(_)));
    let limitrofe = validos.iter().any(|e| matches!(e, Efeito::Limitrofe(_)));
    let piora = validos.iter().any(|e| matches!(e, Efeito::Piora(_)));
    let misto = validos.iter().any(|e| matches!(e, Efeito::Misto(_)));
    if misto || ((melhora || pendente || limitrofe) && piora) {
        Decisao::Consultar
    } else if pendente || ((melhora || limitrofe) && incompleto) {
        Decisao::Insuficiente
    } else if limitrofe {
        Decisao::Limitrofe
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
        (Decisao::Limitrofe, _) => {
            let n = SESSOES_LIMITROFE;
            format!(
                "LIMÍTROFE: tendência de 1–2 % sem a rodada extra concluída ({n}×{n} e confirmação {n}×{n}); nunca aplicada"
            )
        }
    }
}

/// Rodada pela qual a decisão saiu: [`LIMITROFE`] quando um Promover tem
/// alguma `MelhoraLimitrofe` (PRD §6.6; vai para `decisoes*.json`, para a
/// proposta e para a evidência).
pub fn rodada(d: Decisao, efeitos: &[Efeito]) -> Option<&'static str> {
    (d == Decisao::Promover
        && efeitos
            .iter()
            .any(|e| matches!(e, Efeito::MelhoraLimitrofe(_))))
    .then_some(LIMITROFE)
}

/// Critério da rodada limítrofe, para a evidência e os relatórios.
pub fn criterio_limitrofe() -> String {
    let n = SESSOES_LIMITROFE;
    format!(
        "rodada limítrofe ({n}×{n}, ganho ≥ {GANHO_MINIMO_LIMITROFE_PCT} %, p ≤ 1/70; confirmação {n}×{n}, p ≤ 1/20)"
    )
}

/// `p ≈ 1/N`, na escala dos limiares (1/70, 1/20).
pub fn formatar_p(p: f64) -> String {
    if p <= 0.0 {
        "p = 0".into()
    } else {
        format!("p ≈ 1/{:.0}", 1.0 / p)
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

/// Uma linha da seção "Tendências" (PRD §6.4, §6.6): ganho < 1 % na
/// descoberta, ou tendência de 1–2 % que a rodada limítrofe não confirmou.
/// Nunca vira regra.
#[derive(Debug, Clone, PartialEq)]
pub struct LinhaTendencia {
    pub candidato: String,
    /// `cenário/api` (no `decidir`, com a execução na frente).
    pub estrato: String,
    pub metrica: &'static str,
    /// `(fase, Δ %, p no sentido bom)`: a descoberta e, se houve, a rodada e
    /// a confirmação limítrofes.
    pub fases: Vec<(&'static str, f64, f64)>,
    pub motivo: &'static str,
}

/// Motivo da tendência de ganho abaixo de 1 %.
pub const MOTIVO_ABAIXO: &str = "ganho < 1 %";
/// Motivo da tendência que a rodada limítrofe não confirmou.
pub const MOTIVO_SEM_CONFIRMAR: &str = "rodada limítrofe sem confirmar";

/// Sessões de um candidato num estrato, por fase.
#[derive(Debug, Clone, Copy)]
pub struct Fases<'a> {
    pub descoberta: Par<'a>,
    pub confirmacao: Option<Par<'a>>,
    pub rodada: Option<Par<'a>>,
    pub rodada_confirmacao: Option<Par<'a>>,
}

/// Δ e p (no sentido bom) de uma métrica num par de sessões.
fn medida((base, cand): Par<'_>, metrica: &str) -> Option<(f64, f64)> {
    let &(_, f, maior_melhor, _) = METRICAS.iter().find(|m| m.0 == metrica)?;
    let (b, c) = (valores(base, f), valores(cand, f));
    if b.is_empty() || c.is_empty() {
        return None;
    }
    Some((delta(&b, &c), p_melhor(&b, &c, maior_melhor)))
}

/// Efeito final de um candidato num estrato e as tendências dele. Com
/// `limitrofe = false` (compostos e execuções `--controle`, PRD §6.6) não há
/// rodada limítrofe nem tendências: só o caminho normal.
pub fn avaliar_candidato(
    candidato: &str,
    estrato: &str,
    f: &Fases<'_>,
    fora: &[Grupo],
    limitrofe: bool,
) -> (Efeito, Vec<LinhaTendencia>) {
    let (base, cand) = f.descoberta;
    let descoberta = efeito_mascarado(base, cand, ALFA_DESCOBERTA, fora);
    let confirmacao = f
        .confirmacao
        .map(|(b, c)| efeito_mascarado(b, c, ALFA_CONFIRMA, fora));
    let normal = efeito_confirmado(descoberta, confirmacao);
    let Some(direcoes) = tendencia(base, cand, fora).filter(|_| limitrofe) else {
        return (normal, Vec::new());
    };
    let linha = |d: &Direcao, motivo: &'static str| {
        let mut fases = vec![("descoberta", d.delta, d.p)];
        for (nome, par) in [
            ("rodada limítrofe", f.rodada),
            ("confirmação limítrofe", f.rodada_confirmacao),
        ] {
            if let Some((delta, p)) = par.and_then(|x| medida(x, d.metrica)) {
                fases.push((nome, delta, p));
            }
        }
        LinhaTendencia {
            candidato: candidato.to_owned(),
            estrato: estrato.to_owned(),
            metrica: d.metrica,
            fases,
            motivo,
        }
    };
    let disparo = |d: &&Direcao| d.ganho >= GANHO_MINIMO_LIMITROFE_PCT;
    let Some(g) = direcoes.iter().find(disparo).map(|d| d.grupo) else {
        // Ganho < 1 %: só tendência, sem rodada.
        let linhas = direcoes.iter().map(|d| linha(d, MOTIVO_ABAIXO)).collect();
        return (normal, linhas);
    };
    let rodada = f
        .rodada
        .map(|(b, c)| efeito_com(b, c, ALFA_DESCOBERTA, GANHO_MINIMO_LIMITROFE_PCT, fora));
    let rodada_conf = f
        .rodada_confirmacao
        .map(|(b, c)| efeito_com(b, c, ALFA_CONFIRMA, GANHO_MINIMO_LIMITROFE_PCT, fora));
    let efeito = efeito_limitrofe(descoberta, g, rodada, rodada_conf);
    let concluida = rodada.is_some_and(|e| e != Efeito::Insuficiente);
    let sem_confirmar = matches!(efeito, Efeito::Tendencia(_))
        || (concluida && efeito == Efeito::Piora(Grupo::Fps) && descoberta == efeito);
    let linhas = if sem_confirmar {
        direcoes
            .iter()
            .filter(disparo)
            .map(|d| linha(d, MOTIVO_SEM_CONFIRMAR))
            .collect()
    } else {
        Vec::new()
    };
    (efeito, linhas)
}

/// Efeitos finais e tendências de uma execução.
#[derive(Debug, Clone, Default)]
pub struct Avaliacao {
    /// Candidato → [(cenário/api, efeito)].
    pub efeitos: BTreeMap<String, Vec<(String, Efeito)>>,
    pub tendencias: Vec<LinhaTendencia>,
}

/// Base e candidato de uma pasta, se os dois têm sessões válidas.
fn par<'a>(g: &'a BTreeMap<String, Vec<Sessao>>, rotulo: &str) -> Option<Par<'a>> {
    match (g.get("base"), g.get(rotulo)) {
        (Some(b), Some(c)) => Some((b, c)),
        _ => None,
    }
}

/// Efeito final de cada candidato em cada estrato de uma execução, com a
/// máscara do `meta.json` dela: candidato → [(cenário/api, efeito)].
pub fn efeitos(pasta: &Path) -> Result<BTreeMap<String, Vec<(String, Efeito)>>, String> {
    Ok(avaliar(pasta)?.efeitos)
}

/// Efeitos e tendências de uma execução, com a máscara do `meta.json` dela.
/// A rodada limítrofe de cada estrato vem das subpastas `limitrofe/` e
/// `limitrofe-confirmacao/` da pasta do próprio estrato.
pub fn avaliar(pasta: &Path) -> Result<Avaliacao, String> {
    let mut efeitos: BTreeMap<String, Vec<(String, Efeito)>> = BTreeMap::new();
    let mut tendencias = Vec::new();
    let meta = ler_meta(pasta).unwrap_or_default();
    let mascara = mascara_do_meta(&meta);
    // Controles só procuram piora (PRD §6.3): sem rodada limítrofe.
    let controle = meta.get("controle").and_then(serde_json::Value::as_bool) == Some(true);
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
        let rodada = sessoes(&p.join(LIMITROFE))?;
        let rodada_conf = sessoes(&p.join(LIMITROFE_CONFIRMACAO))?;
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
            let fases = Fases {
                descoberta: (base, cand),
                confirmacao: par(&conf, rotulo),
                rodada: par(&rodada, rotulo),
                rodada_confirmacao: par(&rodada_conf, rotulo),
            };
            let pode = !controle && !crate::candidatos::eh_composto(rotulo);
            let (e, linhas) = avaliar_candidato(rotulo, &estrato, &fases, &fora, pode);
            efeitos
                .entry(rotulo.to_owned())
                .or_default()
                .push((estrato, e));
            tendencias.extend(linhas);
        }
    }
    Ok(Avaliacao {
        efeitos,
        tendencias,
    })
}

/// Decisão de cada candidato, a partir dos efeitos por estrato.
pub fn decisoes_de(efeitos: &BTreeMap<String, Vec<(String, Efeito)>>) -> BTreeMap<String, Decisao> {
    efeitos
        .iter()
        .map(|(c, v)| {
            let e: Vec<Efeito> = v.iter().map(|(_, e)| *e).collect();
            (c.clone(), decisao(&e))
        })
        .collect()
}

// ── Veredito de “sem piora” ─────────────────────────────────────────────────

/// Veredito de “sem piora” de um candidato: o segundo caminho de entrada da
/// régua do projeto (fonte oficial a favor **mais** medição sem piora).
///
/// A piora é a de sempre, a de [`efeito_com`] ([`DANO_MINIMO`] %, p ≤ 1/20, e
/// uma melhora que vem junto de piora de estabilidade ou de latência): `Piora`
/// e `Misto` em qualquer API, o mesmo que a validação cumulativa recusa
/// ([`validacao_estrato`]) e a decisão trata como “piora”. Nenhum limiar novo,
/// e nenhuma rodada de confirmação: vale o que as medições da descoberta (e
/// da confirmação, se houve) mostraram. Não muda a [`Decisao`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemPiora {
    /// Nenhuma API piorou, e todas foram medidas.
    Sim,
    /// Métrica e API que pioraram (uma entrada por API).
    Nao(Vec<String>),
    /// Sem piora vista, mas faltou medir: o motivo de cada lacuna.
    Indeterminado(Vec<String>),
}

impl std::fmt::Display for SemPiora {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SemPiora::Sim => f.write_str("sim"),
            SemPiora::Nao(v) => write!(f, "não ({})", v.join("; ")),
            SemPiora::Indeterminado(v) => write!(f, "indeterminado ({})", v.join("; ")),
        }
    }
}

impl SemPiora {
    /// A linha do relatório.
    pub fn linha(&self) -> String {
        format!("sem piora: {self}")
    }
}

/// O efeito de um candidato num estrato (API) e, se piorou, o que piorou
/// ([`pioras`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EfeitoDeEstrato {
    /// Como o relatório chama o estrato (`dx11`, `<execução>/livre/dx12`).
    pub estrato: String,
    pub efeito: Efeito,
    pub pioras: Vec<String>,
}

/// Veredito de “sem piora” a partir do efeito de cada estrato. `faltam`: APIs
/// em que o candidato vale e que ninguém mediu; `unidade`: `sessões` ou
/// `boots`, para o texto de “insuficientes”.
///
/// - **não**: algum estrato com `Piora` ou `Misto` (a regra de sempre), ou
///   instável (derrubou ou travou o simulador: a decisão o descarta);
/// - **indeterminado**: sem piora, mas com estrato insuficiente, cortado (a
///   piora ali não foi descartada), com a rodada limítrofe não concluída
///   (a descoberta pode ter escondido a perda de FPS) ou API que falta;
/// - **sim**: o resto, com ao menos um estrato medido.
pub fn sem_piora(estratos: &[EfeitoDeEstrato], faltam: &[String], unidade: &str) -> SemPiora {
    let (mut nao, mut lacunas) = (Vec::new(), Vec::new());
    for e in estratos {
        let nome = &e.estrato;
        match e.efeito {
            Efeito::Piora(_) | Efeito::Misto(_) if e.pioras.is_empty() => {
                nao.push(format!("{nome}: {}", e.efeito));
            }
            Efeito::Piora(_) | Efeito::Misto(_) => {
                nao.push(format!("{nome}: {}", e.pioras.join("; ")));
            }
            Efeito::Instavel => {
                nao.push(format!("{nome}: instável (derrubou ou travou o simulador)"));
            }
            Efeito::Insuficiente => lacunas.push(format!(
                "{nome}: {unidade} insuficientes ({MIN_SESSOES} de cada lado, no mínimo)"
            )),
            Efeito::Cortado => lacunas.push(format!(
                "{nome}: cortado em 2 contra 2, a piora não foi descartada"
            )),
            Efeito::Limitrofe(_) => {
                lacunas.push(format!("{nome}: rodada limítrofe não concluída"));
            }
            Efeito::Melhora(_)
            | Efeito::Pendente(_)
            | Efeito::Neutro
            | Efeito::MelhoraLimitrofe(_)
            | Efeito::Tendencia(_) => {}
        }
    }
    if !nao.is_empty() {
        return SemPiora::Nao(nao);
    }
    lacunas.extend(faltam.iter().map(|api| format!("falta medir {api}")));
    if estratos.is_empty() && faltam.is_empty() {
        lacunas.push("nenhuma API medida".into());
    }
    if lacunas.is_empty() {
        SemPiora::Sim
    } else {
        SemPiora::Indeterminado(lacunas)
    }
}

/// Métricas dos `grupos` (fora da máscara) em que `cand` ficou pior que
/// `base` pela piora de sempre ([`comparar`]): nome e Δ da mediana, em %.
fn metricas_piores(
    (base, cand): Par<'_>,
    grupos: &[Grupo],
    fora: &[Grupo],
) -> Vec<(&'static str, f64)> {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| grupos.contains(g) && no_veredito(*g, fora))
        .filter_map(|(nome, f, maior_melhor, _)| {
            let (b, c) = (valores(base, *f), valores(cand, *f));
            if b.is_empty() || c.is_empty() {
                return None;
            }
            match comparar(&b, &c, *maior_melhor) {
                (d, Veredito::Pior) => Some((*nome, d)),
                _ => None,
            }
        })
        .collect()
}

/// O que piorou num estrato, uma entrada por fase medida em que o efeito dela
/// ([`efeito_com`], com os limiares da fase) é `Piora` ou `Misto`: as métricas
/// e o Δ da mediana, em %. A piora de um `Piora(g)` é a do grupo `g`; a de um
/// `Misto(g)`, a do grupo `g` e a de estabilidade e latência (a perda de FPS
/// junto de uma melhora é aceita). Fora da descoberta, a entrada diz a fase.
pub fn pioras(f: &Fases<'_>, fora: &[Grupo]) -> Vec<String> {
    let fases = [
        ("", Some(f.descoberta), ALFA_DESCOBERTA, GANHO_MINIMO),
        (
            " na confirmação",
            f.confirmacao,
            ALFA_CONFIRMA,
            GANHO_MINIMO,
        ),
        (
            " na rodada limítrofe",
            f.rodada,
            ALFA_DESCOBERTA,
            GANHO_MINIMO_LIMITROFE_PCT,
        ),
        (
            " na confirmação da rodada limítrofe",
            f.rodada_confirmacao,
            ALFA_CONFIRMA,
            GANHO_MINIMO_LIMITROFE_PCT,
        ),
    ];
    let mut v = Vec::new();
    for (fase, par, alfa, ganho) in fases {
        let Some((base, cand)) = par else {
            continue;
        };
        let grupos = match efeito_com(base, cand, alfa, ganho, fora) {
            Efeito::Piora(g) => vec![g],
            Efeito::Misto(g) => vec![g, Grupo::Estabilidade, Grupo::Latencia],
            _ => continue,
        };
        let metricas: Vec<String> = metricas_piores((base, cand), &grupos, fora)
            .iter()
            .map(|(nome, d)| format!("{nome} {d:+.2}%"))
            .collect();
        if !metricas.is_empty() {
            v.push(format!("{}{fase}", metricas.join(", ")));
        }
    }
    v
}

/// [`pioras`] de um candidato lido da pasta de um estrato (`<cenário>/<api>`
/// de uma execução, com as subpastas da confirmação e da rodada limítrofe).
pub fn pioras_do_estrato(
    pasta: &Path,
    candidato: &str,
    fora: &[Grupo],
) -> Result<Vec<String>, String> {
    let vazio = Vec::new();
    let l = ler(pasta)?;
    let base = l.grupos.get("base").unwrap_or(&vazio);
    let cand = l.grupos.get(candidato).unwrap_or(&vazio);
    let conf = sessoes(&pasta.join(CONFIRMACAO))?;
    let rodada = sessoes(&pasta.join(LIMITROFE))?;
    let rodada_conf = sessoes(&pasta.join(LIMITROFE_CONFIRMACAO))?;
    let fases = Fases {
        descoberta: (base, cand),
        confirmacao: par(&conf, candidato),
        rodada: par(&rodada, candidato),
        rodada_confirmacao: par(&rodada_conf, candidato),
    };
    Ok(pioras(&fases, fora))
}

/// A rodada limítrofe de cada estrato é da mesma execução que a descoberta
/// (PRD §6.4): candidato em `limitrofe/` sem sessões (válidas ou recusadas)
/// na descoberta do estrato, ou em `limitrofe-confirmacao/` sem a rodada, é
/// erro.
pub fn conferir_rodadas(pasta: &Path) -> Result<(), String> {
    for (cenario, api, p) in pastas_estratos(pasta) {
        let descoberta = rotulos_da_pasta(&p)?;
        let rodada = rotulos_da_pasta(&p.join(LIMITROFE))?;
        let conf = rotulos_da_pasta(&p.join(LIMITROFE_CONFIRMACAO))?;
        for (sub, antes, nome_antes, agora) in [
            (LIMITROFE, &descoberta, "descoberta", &rodada),
            (LIMITROFE_CONFIRMACAO, &rodada, "rodada limítrofe", &conf),
        ] {
            if let Some(r) = agora.iter().find(|r| !antes.contains(*r)) {
                return Err(format!(
                    "{cenario}/{api}/{sub}: “{r}” sem a {nome_antes} nesta execução (a rodada limítrofe só vale na mesma execução da descoberta)"
                ));
            }
        }
    }
    Ok(())
}

/// Candidatos com alguma sessão (válida ou recusada) numa pasta, pelos nomes
/// dos arquivos (`<rótulo>-<n>[.recusada].{csv,json,quadros}`), sem ler as
/// sessões e sem a base.
fn rotulos_da_pasta(pasta: &Path) -> Result<BTreeSet<String>, String> {
    if !pasta.is_dir() {
        return Ok(BTreeSet::new());
    }
    Ok(arquivos_da_pasta(pasta)?
        .iter()
        .filter(|a| {
            a.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| ["csv", "json", "quadros"].contains(&x))
        })
        .map(|a| nome_sem_extensao(a))
        .map(|n| {
            n.strip_suffix(MARCA_RECUSADA)
                .map_or(n.clone(), str::to_owned)
        })
        .filter(|n| eh_sessao(n))
        .map(|n| rotulo_da_sessao(&n))
        .filter(|r| r != "base")
        .collect())
}

/// ` --sim <x>` para os comandos sugeridos (nada para o `nvt-sim`).
fn opcao_sim(sim: Simulador) -> String {
    match sim {
        Simulador::NvtSim => String::new(),
        s => format!(" --sim {}", s.opcao()),
    }
}

/// Instruções para tirar um candidato de "insuficiente": completar o estrato
/// cortado ou com poucas sessões válidas, confirmar a melhora pendente
/// (PRD §6.1) e refazer o estrato com a rodada limítrofe não concluída.
pub fn completar(candidato: &str, por_estrato: &[(String, Efeito)], sim: Simulador) -> Vec<String> {
    let sim = opcao_sim(sim);
    por_estrato
        .iter()
        .filter_map(|(estrato, e)| {
            let api = estrato.rsplit('/').next()?;
            let (o_que, extra) = match e {
                Efeito::Cortado => (format!("completar {estrato}"), " --sem-corte"),
                Efeito::Insuficiente => (format!("completar {estrato}"), ""),
                Efeito::Pendente(_) => (format!("confirmar {estrato}"), ""),
                Efeito::Limitrofe(_) => (
                    format!("refazer {estrato} (rodada limítrofe não concluída)"),
                    "",
                ),
                _ => return None,
            };
            Some(format!(
                "{o_que}: `nvt-medir auto {candidato}{extra} --apis {api}{sim}`"
            ))
        })
        .collect()
}

/// Saídas `LIMÍTROFE` de um candidato (PRD §6.4): uma por estrato com a
/// rodada extra não concluída. Nunca aplicadas.
pub fn linhas_limitrofe(
    candidato: &str,
    por_estrato: &[(String, Efeito)],
    sim: Simulador,
) -> Vec<String> {
    let sim = opcao_sim(sim);
    por_estrato
        .iter()
        .filter(|(_, e)| matches!(e, Efeito::Limitrofe(_)))
        .filter_map(|(estrato, _)| {
            let api = estrato.rsplit('/').next()?;
            Some(format!(
                "LIMÍTROFE: {candidato} — rodada extra não concluída em {estrato}; refazer `nvt-medir auto {candidato} --apis {api}{sim}`"
            ))
        })
        .collect()
}

/// Seção "Tendências" (PRD §6.4, §6.6): por candidato e estrato, a métrica,
/// o Δ e o p de cada fase. Nunca vira regra.
pub fn texto_tendencias(linhas: &[LinhaTendencia]) -> String {
    use std::fmt::Write;
    let mut t = String::from(
        "══ Tendências (ganho < 1 % ou rodada limítrofe sem confirmar; nunca viram regra) ══\n",
    );
    if linhas.is_empty() {
        t.push_str("nenhuma.\n");
    }
    for l in linhas {
        let fases: Vec<String> = l
            .fases
            .iter()
            .map(|(f, d, p)| format!("{f} {d:+.2}% ({})", formatar_p(*p)))
            .collect();
        let _ = writeln!(
            t,
            "{:<30} {} · {}: {} — {}",
            l.candidato,
            l.estrato,
            l.metrica,
            fases.join(" · "),
            l.motivo
        );
    }
    t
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
            let (d, v) = comparar_com(&b, &c, *maior_melhor, ALFA_DANO, GANHO_MINIMO);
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
        return texto_pasta(pasta, &[], ALFA_DESCOBERTA, GANHO_MINIMO);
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
        t.push_str(&texto_pasta(p, &fora, ALFA_DESCOBERTA, GANHO_MINIMO)?);
        let conf = p.join(CONFIRMACAO);
        if conf.is_dir() {
            let _ = writeln!(t, "\n── confirmação (sessões novas) ──");
            t.push_str(&texto_pasta(&conf, &fora, ALFA_DESCOBERTA, GANHO_MINIMO)?);
        }
        let n = SESSOES_LIMITROFE;
        for (sub, titulo, alfa) in [
            (
                LIMITROFE,
                format!(
                    "rodada limítrofe ({n}×{n}, sessões novas; melhora ≥ {GANHO_MINIMO_LIMITROFE_PCT} %, p ≤ 1/70)"
                ),
                ALFA_DESCOBERTA,
            ),
            (
                LIMITROFE_CONFIRMACAO,
                format!(
                    "confirmação da rodada limítrofe ({n}×{n}; melhora ≥ {GANHO_MINIMO_LIMITROFE_PCT} %, p ≤ 1/20)"
                ),
                ALFA_CONFIRMA,
            ),
        ] {
            let d = p.join(sub);
            if d.is_dir() {
                let _ = writeln!(t, "\n── {titulo} ──");
                t.push_str(&texto_pasta(&d, &fora, alfa, GANHO_MINIMO_LIMITROFE_PCT)?);
            }
        }
        t.push('\n');
    }
    if meta.get("controle").and_then(|v| v.as_bool()) == Some(true) {
        t.push_str(&texto_controle(&estratos)?);
        t.push('\n');
    }
    let _ = writeln!(
        t,
        "══ decisão (estabilidade > latência > FPS; teste U exato, p ≤ 1/70 e confirmação; tendência de 1–2 %: {}) ══",
        criterio_limitrofe()
    );
    let instaveis = instaveis(pasta);
    let av = avaliar(pasta)?;
    for (rotulo, por_estrato) in &av.efeitos {
        let lista: Vec<String> = por_estrato
            .iter()
            .map(|(a, e)| format!("{a}: {e}"))
            .collect();
        let e: Vec<Efeito> = por_estrato.iter().map(|(_, e)| *e).collect();
        let d = decisao(&e);
        let _ = writeln!(
            t,
            "{rotulo:<30} {}\n{:<30} → {}{}",
            lista.join(" · "),
            "",
            texto_decisao(d, crate::candidatos::rejulga(rotulo)),
            if rodada(d, &e).is_some() {
                " (entrou pela rodada limítrofe)"
            } else {
                ""
            }
        );
        if d == Decisao::Limitrofe {
            for l in linhas_limitrofe(rotulo, por_estrato, sim) {
                let _ = writeln!(t, "{:<30}   {l}", "");
            }
        }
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
    t.push('\n');
    t.push_str(&texto_tendencias(&av.tendencias));
    Ok(t)
}

/// Relatório de uma pasta: sessões, recusadas e cada rótulo contra `base`
/// (sem os grupos `fora`, a máscara da API), com `alfa` e `ganho_minimo`
/// (em %) como limiares da melhora.
fn texto_pasta(
    pasta: &Path,
    fora: &[Grupo],
    alfa: f64,
    ganho_minimo: f64,
) -> Result<String, String> {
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
        for l in comparacao(base, cand, alfa, ganho_minimo) {
            let _ = writeln!(t, "{l}");
        }
        let _ = writeln!(
            t,
            "  → {}",
            efeito_com(base, cand, alfa, ganho_minimo, fora)
        );
    }
    Ok(t)
}

pub fn imprimir(pasta: &Path) -> Result<(), String> {
    print!("{}", texto(pasta)?);
    Ok(())
}

/// Grava uma sessão sintética `<nome>.csv` (em ms, sem PresentMon): 200
/// quadros alternando `k/1024` ms e 1,25× isso. A oscilação fica igual bit a
/// bit em toda sessão; FPS, 1% low e frametime p99 seguem `k`.
#[cfg(test)]
pub(crate) fn gravar_ft(dir: &Path, nome: &str, k: u32) {
    let ft = f64::from(k) / 1024.0;
    let mut s = String::from("Application,MsBetweenPresents\n");
    for i in 0..200 {
        let v = if i % 2 == 0 { ft } else { ft * 1.25 };
        s.push_str(&format!("jogo.exe,{v}\n"));
    }
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{nome}.csv")), s).unwrap();
}

/// `n` sessões `<rótulo>-1` … `<rótulo>-n` com `k`, `k + 1`, ….
#[cfg(test)]
pub(crate) fn gravar_fts(dir: &Path, rotulo: &str, k: u32, n: u32) {
    for i in 0..n {
        gravar_ft(dir, &format!("{rotulo}-{}", i + 1), k + i);
    }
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

    fn ef_estrato(nome: &str, efeito: Efeito) -> EfeitoDeEstrato {
        EfeitoDeEstrato {
            estrato: nome.into(),
            efeito,
            pioras: Vec::new(),
        }
    }

    #[test]
    fn sem_piora_e_a_regra_de_piora_de_sempre() {
        use Efeito::*;
        let g = Grupo::Estabilidade;
        let sem = |estratos: &[EfeitoDeEstrato]| sem_piora(estratos, &[], "sessões");
        // Nenhum destes é piora, nem a melhora ainda sem confirmação.
        for e in [
            Neutro,
            Melhora(g),
            Pendente(g),
            MelhoraLimitrofe(g),
            Tendencia(g),
        ] {
            assert_eq!(sem(&[ef_estrato("dx11", e)]), SemPiora::Sim, "{e}");
        }
        // Piora e misto, em qualquer grupo, são os da decisão: com a melhora
        // noutra API, continua "não".
        for e in [Piora(g), Piora(Grupo::Fps), Misto(Grupo::Latencia)] {
            let v = sem(&[ef_estrato("dx12", Melhora(g)), ef_estrato("dx11", e)]);
            assert_eq!(v, SemPiora::Nao(vec![format!("dx11: {e}")]));
        }
        let v = sem(&[ef_estrato("dx11", Instavel)]);
        let instavel = "dx11: instável (derrubou ou travou o simulador)";
        assert_eq!(v, SemPiora::Nao(vec![instavel.into()]));
        // Com a métrica e a API que pioraram.
        let mut dx11 = ef_estrato("dx11", Piora(g));
        dx11.pioras = vec![
            "oscilação +1.86%".into(),
            "1% low -1.50% na confirmação".into(),
        ];
        let v = sem(&[ef_estrato("dx12", Neutro), dx11]);
        assert_eq!(
            v.linha(),
            "sem piora: não (dx11: oscilação +1.86%; 1% low -1.50% na confirmação)"
        );
    }

    #[test]
    fn sem_piora_indeterminado_diz_o_que_faltou() {
        use Efeito::*;
        let g = Grupo::Estabilidade;
        let v = sem_piora(
            &[
                ef_estrato("dx11", Insuficiente),
                ef_estrato("dx12", Cortado),
                ef_estrato("vulkan", Limitrofe(g)),
            ],
            &["dx9".into()],
            "boots",
        );
        assert_eq!(
            v.linha(),
            "sem piora: indeterminado (dx11: boots insuficientes (4 de cada lado, no mínimo); \
             dx12: cortado em 2 contra 2, a piora não foi descartada; \
             vulkan: rodada limítrofe não concluída; falta medir dx9)"
        );
        // Sem nenhum estrato, não há o que dizer.
        let v = sem_piora(&[], &[], "sessões");
        assert_eq!(v.linha(), "sem piora: indeterminado (nenhuma API medida)");
        // Uma API que falta tira o "sim" de quem está limpo nas outras.
        let v = sem_piora(&[ef_estrato("dx12", Neutro)], &["dx11".into()], "sessões");
        assert_eq!(v, SemPiora::Indeterminado(vec!["falta medir dx11".into()]));
        // Piora vista vale mais que o que falta: o "não" já se sabe.
        let v = sem_piora(
            &[
                ef_estrato("dx11", Insuficiente),
                ef_estrato("dx12", Piora(g)),
            ],
            &["vulkan".into()],
            "sessões",
        );
        assert_eq!(v, SemPiora::Nao(vec!["dx12: piora (estabilidade)".into()]));
    }

    #[test]
    fn pioras_dizem_a_metrica_que_a_regra_de_piora_viu() {
        let base = quatro(|d| sessao(10.0 + d, 5.0, 200.0 + d, 8.0));
        let fases = |cand, confirmacao| Fases {
            descoberta: (&base, cand),
            confirmacao,
            rodada: None,
            rodada_confirmacao: None,
        };
        // Oscilação 30 % maior, e só ela: piora de estabilidade.
        let pior = quatro(|d| sessao(13.0 + d, 5.0, 200.0 + d, 8.0));
        assert_eq!(efeito(&base, &pior), Efeito::Piora(Grupo::Estabilidade));
        assert_eq!(pioras(&fases(&pior, None), &[]), ["oscilação +29.56%"]);
        // A máscara da API tira o grupo, e com ele a piora.
        assert!(pioras(&fases(&pior, None), &[Grupo::Estabilidade]).is_empty());
        // Oscilação menor, mas CPU→tela 25 % maior: misto, e a piora é a da
        // latência, não a melhora.
        let misto = quatro(|d| sessao(7.0 + d, 5.0, 200.0 + d, 10.0));
        assert_eq!(efeito(&base, &misto), Efeito::Misto(Grupo::Estabilidade));
        assert_eq!(
            pioras(&fases(&misto, None), &[]),
            ["CPU→tela média +25.00%, CPU→tela p99 +25.00%"]
        );
        // Só o FPS cai, sem melhora: é piora (a decisão a descarta)...
        let menos_fps = quatro(|d| sessao(10.0 + d, 5.0, 150.0 + d, 8.0));
        assert_eq!(efeito(&base, &menos_fps), Efeito::Piora(Grupo::Fps));
        assert_eq!(pioras(&fases(&menos_fps, None), &[]), ["FPS médio -24.98%"]);
        // ... mas junto de uma melhora é aceito, e não aparece.
        let melhor = quatro(|d| sessao(7.0 + d, 5.0, 150.0 + d, 8.0));
        assert_eq!(efeito(&base, &melhor), Efeito::Melhora(Grupo::Estabilidade));
        assert!(pioras(&fases(&melhor, None), &[]).is_empty());
        // A piora que só a confirmação viu diz a fase.
        let bom = quatro(|d| sessao(7.0 + d, 5.0, 200.0 + d, 8.0));
        let f = fases(&bom, Some((&base, &pior)));
        assert_eq!(pioras(&f, &[]), ["oscilação +29.56% na confirmação"]);
        // Sem piora em fase nenhuma: nada a dizer.
        assert!(pioras(&fases(&bom, Some((&base, &bom))), &[]).is_empty());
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

    // ── rodada limítrofe (M18, test-spec §1.4.1) ────────────────────────────

    fn oito(f: impl Fn(f64) -> Sessao) -> Vec<Sessao> {
        (0..8).map(|i| f(f64::from(i) / 10.0)).collect()
    }

    fn fps(s: &[Sessao]) -> Vec<f64> {
        s.iter().map(|x| x.fps_medio).collect()
    }

    #[test]
    fn limiares_inalterados() {
        // Os de 3eb74b8: o caminho normal não muda com a rodada limítrofe.
        assert_eq!(GANHO_MINIMO, 2.0);
        assert_eq!(DANO_MINIMO, 1.0);
        assert_eq!(MIN_SESSOES, 4);
        assert_eq!(ALFA_DESCOBERTA, 1.0 / 70.0 + 1e-12);
        assert_eq!(ALFA_DANO, 1.0 / 20.0 + 1e-12);
        assert_eq!(ALFA_CONFIRMA, 1.0 / 20.0 + 1e-12);
    }

    #[test]
    fn constantes_limitrofe() {
        assert_eq!(GANHO_MINIMO_LIMITROFE, 0.01);
        // Fração → %: o piso limítrofe é 1 %, o mesmo da piora.
        assert_eq!(GANHO_MINIMO_LIMITROFE * 100.0, DANO_MINIMO);
        assert_eq!(GANHO_MINIMO_LIMITROFE_PCT, 1.0);
        // % → fração.
        assert_eq!(DANO_MINIMO / 100.0, GANHO_MINIMO_LIMITROFE);
        assert_eq!(SESSOES_LIMITROFE, 8);
        assert_eq!(
            criterio_limitrofe(),
            "rodada limítrofe (8×8, ganho ≥ 1 %, p ≤ 1/70; confirmação 8×8, p ≤ 1/20)"
        );
    }

    #[test]
    fn piso_geral_inalterado() {
        let base = [200.0, 200.1, 200.2, 200.3];
        // Faixas separadas (p = 1/70) e +1,5 %: ruído.
        let mais_1_5 = [203.0, 203.1, 203.2, 203.3];
        assert_eq!(comparar(&base, &mais_1_5, true).1, Veredito::Ruido);
        let b = quatro(|d| sessao(10.0, 5.0, 200.0 + d, 8.0));
        let c = quatro(|d| sessao(10.0, 5.0, 203.0 + d, 8.0));
        assert_eq!(efeito(&b, &c), Efeito::Neutro);
        // +2,5 %: melhor, como hoje.
        let mais_2_5 = [205.0, 205.1, 205.2, 205.3];
        assert_eq!(comparar(&base, &mais_2_5, true).1, Veredito::Melhor);
        let c = quatro(|d| sessao(10.0, 5.0, 205.0 + d, 8.0));
        assert_eq!(efeito(&b, &c), Efeito::Melhora(Grupo::Fps));
    }

    #[test]
    fn limitrofe_dispara() {
        let base = quatro(|d| sessao(10.0, 5.0, 200.0 + d, 8.0));
        // FPS +1,5 %: toda sessão do candidato acima da mediana da base e
        // toda da base abaixo da do candidato.
        let cand = quatro(|d| sessao(10.0, 5.0, 203.0 + d, 8.0));
        assert_eq!(efeito(&base, &cand), Efeito::Neutro);
        assert_eq!(limitrofe(&base, &cand, &[]), Some(Grupo::Fps));
        assert_eq!(
            efeito_descoberta(&base, &cand, &[]),
            Efeito::Limitrofe(Grupo::Fps)
        );
        // Uma sessão do candidato do lado ruim da mediana da base.
        let mut um_ruim = cand.clone();
        um_ruim[3].fps_medio = 200.1;
        assert!(!mesma_direcao(&fps(&base), &fps(&um_ruim), true));
        assert_eq!(limitrofe(&base, &um_ruim, &[]), None);
        // +0,9 %: sem rodada; fica em Tendências (< 1 %).
        let pouco = quatro(|d| sessao(10.0, 5.0, 201.75 + d, 8.0));
        assert_eq!(limitrofe(&base, &pouco, &[]), None);
        let t = tendencia(&base, &pouco, &[]).unwrap();
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t[0].metrica, "FPS médio");
        assert!(t[0].ganho > 0.0 && t[0].ganho < 1.0, "{t:?}");
        let (e, linhas) = avaliar_candidato(
            "x",
            "livre/dx12",
            &Fases {
                descoberta: (&base, &pouco),
                confirmacao: None,
                rodada: None,
                rodada_confirmacao: None,
            },
            &[],
            true,
        );
        assert_eq!(e, Efeito::Neutro);
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].motivo, MOTIVO_ABAIXO);
        // +2,7 % com todas as sessões na mesma direção, mas um par invertido
        // (p = 2/70): ruído, fora da rodada (PRD §11.7).
        let larga =
            |v: [f64; 4]| -> Vec<Sessao> { v.iter().map(|f| sessao(10.0, 5.0, *f, 8.0)).collect() };
        let base_l = larga([200.0, 200.1, 200.2, 205.5]);
        let cand_l = larga([200.3, 205.6, 205.7, 205.8]);
        assert!(mesma_direcao(&fps(&base_l), &fps(&cand_l), true));
        assert!(delta(&fps(&base_l), &fps(&cand_l)) >= GANHO_MINIMO);
        assert_eq!(efeito(&base_l, &cand_l), Efeito::Neutro);
        assert_eq!(limitrofe(&base_l, &cand_l, &[]), None);
    }

    #[test]
    fn limitrofe_sem_piora_prioritaria() {
        let base = quatro(|d| sessao(10.0, 5.0 + d / 10.0, 200.0 + d, 8.0 + d / 10.0));
        // FPS +1,5 % com frametime p99 pior (+2 %, separado): sem disparo.
        let cand = quatro(|d| sessao(10.0, 5.1 + d / 10.0, 203.0 + d, 8.0 + d / 10.0));
        assert_eq!(efeito(&base, &cand), Efeito::Piora(Grupo::Estabilidade));
        assert_eq!(limitrofe(&base, &cand, &[]), None);
        // Latência +1,4 % com FPS pior: dispara (perder FPS é aceito).
        let cand = quatro(|d| sessao(10.0, 5.0 + d / 10.0, 190.0 + d, 7.89 + d / 10.0));
        assert_eq!(efeito(&base, &cand), Efeito::Piora(Grupo::Fps));
        assert_eq!(limitrofe(&base, &cand, &[]), Some(Grupo::Latencia));
        // Descoberta com melhora (caminho normal) ou mista: sem disparo.
        let melhora = quatro(|d| sessao(7.0 + d, 5.0 + d / 10.0, 203.0 + d, 8.0 + d / 10.0));
        assert_eq!(
            efeito(&base, &melhora),
            Efeito::Melhora(Grupo::Estabilidade)
        );
        assert_eq!(limitrofe(&base, &melhora, &[]), None);
        let misto = quatro(|d| sessao(7.0 + d, 5.1 + d / 10.0, 203.0 + d, 8.0 + d / 10.0));
        assert_eq!(efeito(&base, &misto), Efeito::Misto(Grupo::Estabilidade));
        assert_eq!(limitrofe(&base, &misto, &[]), None);
    }

    #[test]
    fn limitrofe_ordem_dos_grupos() {
        let base = quatro(|d| sessao(10.0 + d / 10.0, 5.0, 200.0, 8.0 + d / 10.0));
        // Tendência em estabilidade (oscilação −1,4 %) e em latência.
        let cand = quatro(|d| sessao(9.86 + d / 10.0, 5.0, 200.0, 7.89 + d / 10.0));
        assert_eq!(efeito(&base, &cand), Efeito::Neutro);
        assert_eq!(limitrofe(&base, &cand, &[]), Some(Grupo::Estabilidade));
        let so_latencia = quatro(|d| sessao(10.0 + d / 10.0, 5.0, 200.0, 7.89 + d / 10.0));
        assert_eq!(limitrofe(&base, &so_latencia, &[]), Some(Grupo::Latencia));
    }

    #[test]
    fn limitrofe_respeita_mascara() {
        let base = quatro(|d| sessao(10.0 + d / 10.0, 5.0, 200.0, 8.0 + d / 10.0));
        let fora = [Grupo::Latencia];
        // Tendência só na latência, mascarada: nada.
        let so_latencia = quatro(|d| sessao(10.0 + d / 10.0, 5.0, 200.0, 7.89 + d / 10.0));
        assert_eq!(limitrofe(&base, &so_latencia, &[]), Some(Grupo::Latencia));
        assert_eq!(limitrofe(&base, &so_latencia, &fora), None);
        // Latência pior: bloqueia; mascarada, não bloqueia a estabilidade.
        let latencia_pior = quatro(|d| sessao(9.86 + d / 10.0, 5.0, 200.0, 8.5 + d / 10.0));
        assert_eq!(limitrofe(&base, &latencia_pior, &[]), None);
        assert_eq!(
            limitrofe(&base, &latencia_pior, &fora),
            Some(Grupo::Estabilidade)
        );
    }

    #[test]
    fn limitrofe_sessoes_insuficientes() {
        let base = quatro(|d| sessao(10.0, 5.0, 200.0 + d, 8.0));
        let cand = quatro(|d| sessao(10.0, 5.0, 203.0 + d, 8.0));
        assert_eq!(limitrofe(&base, &cand, &[]), Some(Grupo::Fps));
        // 3 válidas de um lado (depois das recusadas).
        assert_eq!(limitrofe(&base, &cand[..3], &[]), None);
        assert_eq!(limitrofe(&base[..3], &cand, &[]), None);
    }

    #[test]
    fn efeito_com_ganho_minimo() {
        let base = oito(|d| sessao(10.0, 5.0, 200.0 + d, 8.0));
        let piso = GANHO_MINIMO_LIMITROFE * 100.0;
        // +1,4 %, separado (p = 1/12870): melhora com o piso limítrofe, não
        // com o geral.
        let c = oito(|d| sessao(10.0, 5.0, 202.75 + d, 8.0));
        assert_eq!(
            efeito_com(&base, &c, ALFA_DESCOBERTA, piso, &[]),
            Efeito::Melhora(Grupo::Fps)
        );
        assert_eq!(
            efeito_com(&base, &c, ALFA_DESCOBERTA, GANHO_MINIMO, &[]),
            Efeito::Neutro
        );
        // +0,9 %: neutro.
        let c = oito(|d| sessao(10.0, 5.0, 201.8 + d, 8.0));
        assert_eq!(
            efeito_com(&base, &c, ALFA_DESCOBERTA, piso, &[]),
            Efeito::Neutro
        );
        // Piora de 1 % com p ≤ 1/20: a mesma com qualquer piso.
        let c = oito(|d| sessao(10.0, 5.0, 197.9 + d, 8.0));
        for g in [piso, GANHO_MINIMO] {
            assert_eq!(
                efeito_com(&base, &c, ALFA_DESCOBERTA, g, &[]),
                Efeito::Piora(Grupo::Fps)
            );
        }
        assert_eq!(efeito(&base, &c), Efeito::Piora(Grupo::Fps));
    }

    #[test]
    fn rodada_limitrofe() {
        use Efeito::*;
        let (e, l, f) = (Grupo::Estabilidade, Grupo::Latencia, Grupo::Fps);
        let r = efeito_limitrofe;
        // Rodada e confirmação com melhora no mesmo grupo.
        assert_eq!(
            r(Neutro, e, Some(Melhora(e)), Some(Melhora(e))),
            MelhoraLimitrofe(e)
        );
        assert_eq!(
            r(Piora(f), l, Some(Melhora(l)), Some(Melhora(l))),
            MelhoraLimitrofe(l)
        );
        // Confirmação noutro grupo ou sem repetir: tendência.
        assert_eq!(
            r(Neutro, e, Some(Melhora(e)), Some(Melhora(l))),
            Tendencia(e)
        );
        assert_eq!(r(Neutro, e, Some(Melhora(e)), Some(Neutro)), Tendencia(e));
        // Rodada pior ou mista: piora ou misto.
        assert_eq!(r(Neutro, e, Some(Piora(l)), None), Piora(l));
        assert_eq!(r(Neutro, e, Some(Misto(e)), None), Misto(e));
        // Melhora que piora na confirmação: misto.
        assert_eq!(r(Neutro, e, Some(Melhora(e)), Some(Piora(f))), Misto(e));
        // Sem melhora na rodada: tendência; descoberta com FPS pior fica pior.
        assert_eq!(r(Neutro, l, Some(Neutro), None), Tendencia(l));
        assert_eq!(r(Piora(f), l, Some(Neutro), None), Piora(f));
        assert_eq!(r(Piora(f), l, Some(Melhora(l)), Some(Neutro)), Piora(f));
        // Não concluída: limítrofe.
        assert_eq!(r(Neutro, e, None, None), Limitrofe(e));
        assert_eq!(r(Neutro, e, Some(Insuficiente), None), Limitrofe(e));
        assert_eq!(r(Neutro, e, Some(Melhora(e)), None), Limitrofe(e));
    }

    #[test]
    fn decisao_limitrofe() {
        use Efeito::*;
        let g = Grupo::Fps;
        assert_eq!(decisao(&[MelhoraLimitrofe(g), Neutro]), Decisao::Promover);
        assert_eq!(
            decisao(&[MelhoraLimitrofe(g), Piora(g)]),
            Decisao::Consultar
        );
        assert_eq!(decisao(&[Limitrofe(g), Neutro]), Decisao::Limitrofe);
        assert_eq!(decisao(&[Limitrofe(g), Melhora(g)]), Decisao::Limitrofe);
        assert_eq!(decisao(&[Limitrofe(g), Piora(g)]), Decisao::Consultar);
        assert_eq!(decisao(&[Tendencia(g), Neutro]), Decisao::SemEfeito);
        assert_eq!(decisao(&[Tendencia(g), Piora(g)]), Decisao::Descartar);
        assert_eq!(
            decisao(&[Cortado, MelhoraLimitrofe(g)]),
            Decisao::Insuficiente
        );
        assert_eq!(decisao(&[Cortado, Limitrofe(g)]), Decisao::Insuficiente);
        // A rodada vai para decisoes*.json só num Promover por ela.
        assert_eq!(
            rodada(Decisao::Promover, &[MelhoraLimitrofe(g), Melhora(g)]),
            Some("limitrofe")
        );
        assert_eq!(rodada(Decisao::Promover, &[Melhora(g)]), None);
        assert_eq!(
            rodada(Decisao::Consultar, &[MelhoraLimitrofe(g), Piora(g)]),
            None
        );
        assert!(texto_decisao(Decisao::Limitrofe, None).starts_with("LIMÍTROFE"));
        let por = vec![("jogo/vulkan".to_owned(), Limitrofe(g))];
        assert_eq!(
            linhas_limitrofe("x", &por, Simulador::Bevy),
            [
                "LIMÍTROFE: x — rodada extra não concluída em jogo/vulkan; refazer `nvt-medir auto x --apis vulkan --sim bevy`"
            ]
        );
        assert_eq!(
            completar("x", &por, Simulador::Bevy),
            [
                "refazer jogo/vulkan (rodada limítrofe não concluída): `nvt-medir auto x --apis vulkan --sim bevy`"
            ]
        );
    }

    #[test]
    fn tendencias_no_texto() {
        let exec = pasta_de_teste("tendencias");
        let p = exec.join("livre/dx12");
        gravar_fts(&p, "base", 4096, 4);
        // `t`: +1,5 % na descoberta (dispara); a rodada 8×8 não repete
        // (≈ +0,1 %).
        gravar_fts(&p, "t", 4035, 4);
        gravar_fts(&p.join(LIMITROFE), "base", 4096, 8);
        gravar_fts(&p.join(LIMITROFE), "t", 4092, 8);
        // `m`: +0,8 %, todas as sessões na mesma direção: só tendência.
        gravar_fts(&p, "m", 4064, 4);
        let descoberta = ler(&p).unwrap();
        let av = avaliar(&exec).unwrap();
        let t = texto(&exec).unwrap();
        let _ = std::fs::remove_dir_all(&exec);
        // A pasta do estrato não lê as sessões da rodada.
        assert_eq!(descoberta.grupos["base"].len(), 4);
        assert_eq!(
            av.efeitos["t"],
            [(
                "livre/dx12".to_owned(),
                Efeito::Tendencia(Grupo::Estabilidade)
            )]
        );
        assert_eq!(av.efeitos["m"], [("livre/dx12".to_owned(), Efeito::Neutro)]);
        let d = decisoes_de(&av.efeitos);
        assert_eq!(d["t"], Decisao::SemEfeito);
        assert_eq!(d["m"], Decisao::SemEfeito);
        let secao = t.split("══ Tendências").nth(1).expect("seção Tendências");
        let linha = |c: &str, m: &str| {
            secao
                .lines()
                .find(|l| l.starts_with(&format!("{c} ")) && l.contains(m))
                .unwrap_or_else(|| panic!("falta {c} {m} em:\n{secao}"))
                .to_owned()
        };
        let lt = linha("t", "frametime p99");
        assert!(lt.contains("livre/dx12"), "{lt}");
        assert!(lt.contains("descoberta -1."), "{lt}");
        assert!(lt.contains("rodada limítrofe -0."), "{lt}");
        assert!(lt.contains("p ≈ 1/70"), "{lt}");
        assert!(lt.ends_with(MOTIVO_SEM_CONFIRMAR), "{lt}");
        let lm = linha("m", "FPS médio");
        assert!(lm.contains("descoberta +0."), "{lm}");
        assert!(lm.ends_with(MOTIVO_ABAIXO), "{lm}");
        // Nenhuma vira regra.
        assert!(!t.contains("PROMOVER"), "{t}");
        assert!(!t.contains("LIMÍTROFE:"), "{t}");
        assert!(t.contains("── rodada limítrofe (8×8"), "{t}");
    }
}

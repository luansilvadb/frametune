//! Sessão do simulador: CSV do PresentMon em QPC (`--qpc_time`) junto com o
//! registro por quadro do `nvt-sim` (`--quadros`) e o resumo JSON dele.
//!
//! O PresentMon dá, por quadro, o início na CPU (`CPUStartQPC`, que é o fim
//! do Present anterior), o início do Present (`TimeInQPC`) e quando o quadro
//! chegou à tela (`MsUntilDisplayed`, a partir do Present). O simulador grava
//! o início de cada quadro e o instante em que lê a entrada. Os dois casam
//! pelo início do quadro.
//!
//! **Entrada→tela simulada.** A entrada chega a qualquer instante, por igual
//! (como um mouse de 1 kHz). Uma entrada que chega entre a leitura do quadro
//! `k−1` e a do quadro `k` (`a_{k−1}` e `a_k`) aparece na tela com o quadro
//! `k`, em `D_k`; se o quadro `k` não foi exibido, com o próximo exibido. A
//! média pondera cada quadro pelo intervalo que ele cobre (mais entradas caem
//! num quadro longo, o que pune engasgos):
//! `Σ Δ_k (D_k − a_k + Δ_k/2) / Σ Δ_k`, com `Δ_k = a_k − a_{k−1}`. O p99 sai
//! de uma grade de entradas a cada 0,25 ms.
//!
//! **Trava de validade** ([`validar`], PRD §3.4): na janela medida, a sessão
//! só vale com a junção completa, sem V-Sync (`SyncInterval = 0`) e com
//! tearing permitido (`AllowsTearing = 1`, menos no cenário `legado`, blt) em
//! pelo menos 98 % das linhas, o simulador em primeiro plano em pelo menos
//! 90 % do tempo e o Hz do monitor igual do começo ao fim. CSV antigo sem as
//! colunas não passa pelas checagens de V-Sync e tearing.

use std::collections::BTreeMap;

/// Tolerância da junção: início do quadro no simulador e no PresentMon.
const TOLERANCIA_MS: f64 = 0.2;
/// Fração mínima dos quadros do PresentMon na janela que casam com o simulador.
pub const CASAMENTO_MINIMO: f64 = 0.98;
/// Fração mínima dos quadros do simulador que o PresentMon viu (eventos
/// perdidos no buffer do ETW distorcem o frametime).
pub const COBERTURA_MINIMA: f64 = 0.98;
/// Passo da grade de entradas do p99, em ms.
const PASSO_GRADE_MS: f64 = 0.25;
/// Fração mínima das linhas na janela com `SyncInterval = 0`.
pub const SEM_VSYNC_MINIMO: f64 = 0.98;
/// Fração mínima das linhas na janela com `AllowsTearing = 1` (no flip model,
/// `SyncInterval 0` sem tearing não é Immediate).
pub const TEARING_MINIMO: f64 = 0.98;
/// Fração mínima do tempo com o simulador em primeiro plano.
pub const PRIMEIRO_PLANO_MINIMO: f64 = 0.9;

/// Resumo do simulador (`<sessão>.json`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resumo {
    pub pid: u32,
    pub qpc_freq: i64,
    pub qpc_t0: i64,
    pub qpc_fim: i64,
    pub inicio_ms: Option<f64>,
    pub exe: String,
    pub prioridade: Option<u32>,
    pub recursos_jogo: Option<bool>,
    /// Fração do tempo com a janela do simulador em primeiro plano.
    pub primeiro_plano: Option<f64>,
    /// Hz do monitor que o simulador viu (o `nvt-bevy` informa).
    pub hz: Option<u32>,
    /// Cenário `legado` (swap chain blt do `nvt-sim`): sem tearing por
    /// construção.
    pub legado: bool,
}

impl Resumo {
    pub fn de_json(texto: &str) -> Result<Self, String> {
        let v: serde_json::Value =
            serde_json::from_str(texto.trim()).map_err(|e| format!("resumo do simulador: {e}"))?;
        let i = |n: &str| v.get(n).and_then(serde_json::Value::as_i64);
        let falta = |n: &str| format!("resumo do simulador sem “{n}”");
        Ok(Self {
            pid: i("pid").ok_or_else(|| falta("pid"))? as u32,
            qpc_freq: i("qpc_freq").ok_or_else(|| falta("qpc_freq"))?,
            qpc_t0: i("qpc_t0").ok_or_else(|| falta("qpc_t0"))?,
            qpc_fim: i("qpc_fim").ok_or_else(|| falta("qpc_fim"))?,
            inicio_ms: v.get("inicio_ms").and_then(serde_json::Value::as_f64),
            exe: v
                .get("exe")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_owned(),
            prioridade: i("prioridade").map(|p| p as u32),
            recursos_jogo: v.get("recursos_jogo").and_then(serde_json::Value::as_bool),
            primeiro_plano: v.get("primeiro_plano").and_then(serde_json::Value::as_f64),
            hz: i("hz").and_then(|h| u32::try_from(h).ok()),
            legado: v
                .get("legado")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        })
    }
}

/// Um quadro no PresentMon.
#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub cpu_inicio: i64,
    pub present: i64,
    /// Na tela, em QPC; `None` = não exibido.
    pub tela: Option<i64>,
    /// `MsBetweenPresents`.
    pub ft: Option<f64>,
    pub modo: String,
    /// `SyncInterval`; `None` = coluna ausente (CSV antigo) ou ilegível.
    pub sync: Option<u32>,
    /// `AllowsTearing`; `None` = coluna ausente (CSV antigo) ou ilegível.
    pub tearing: Option<bool>,
}

/// Lê o CSV do PresentMon gravado com `--qpc_time`.
pub fn ler_csv(texto: &str, freq: i64) -> Result<Vec<Linha>, String> {
    let mut linhas = texto.lines();
    let cab: Vec<&str> = linhas
        .next()
        .ok_or("CSV vazio")?
        .trim_start_matches('\u{feff}')
        .split(',')
        .collect();
    let col = |n: &str| {
        cab.iter()
            .position(|c| *c == n)
            .ok_or_else(|| format!("CSV sem a coluna {n} (o PresentMon rodou com --qpc_time?)"))
    };
    let (i_ini, i_pres, i_ate, i_ft) = (
        col("CPUStartQPC")?,
        col("TimeInQPC")?,
        col("MsUntilDisplayed")?,
        col("MsBetweenPresents")?,
    );
    let i_modo = cab.iter().position(|c| *c == "PresentMode");
    let i_sync = cab.iter().position(|c| *c == "SyncInterval");
    let i_tearing = cab.iter().position(|c| *c == "AllowsTearing");
    let ms = freq as f64 / 1000.0;
    let mut v = Vec::new();
    for l in linhas {
        let c: Vec<&str> = l.split(',').collect();
        let int = |i: usize| c.get(i).and_then(|x| x.trim().parse::<i64>().ok());
        let real = |i: usize| c.get(i).and_then(|x| x.trim().parse::<f64>().ok());
        let (Some(cpu_inicio), Some(present)) = (int(i_ini), int(i_pres)) else {
            continue;
        };
        v.push(Linha {
            cpu_inicio,
            present,
            tela: real(i_ate)
                .filter(|x| *x >= 0.0)
                .map(|x| present + (x * ms).round() as i64),
            ft: real(i_ft).filter(|x| *x > 0.0),
            modo: i_modo
                .and_then(|i| c.get(i))
                .map(|m| (*m).to_owned())
                .unwrap_or_default(),
            sync: i_sync.and_then(|i| c.get(i)?.trim().parse().ok()),
            tearing: i_tearing.and_then(|i| match c.get(i)?.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            }),
        });
    }
    v.sort_by_key(|l| l.cpu_inicio);
    Ok(v)
}

/// Lê o registro por quadro do simulador: `inicio,amostra` em QPC.
pub fn ler_quadros(texto: &str) -> Result<Vec<(i64, i64)>, String> {
    texto
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (a, b) = l
                .split_once(',')
                .ok_or_else(|| format!("quadro inválido: “{l}”"))?;
            Ok((
                a.trim()
                    .parse()
                    .map_err(|_| format!("quadro inválido: “{l}”"))?,
                b.trim()
                    .parse()
                    .map_err(|_| format!("quadro inválido: “{l}”"))?,
            ))
        })
        .collect()
}

/// Métricas brutas de uma sessão do simulador.
#[derive(Debug, Clone, PartialEq)]
pub struct Medida {
    pub ft: Vec<f64>,
    /// CPU→tela por quadro exibido, em ms.
    pub tela: Vec<f64>,
    pub entrada_media: Option<f64>,
    pub entrada_p99: Option<f64>,
    pub modo: String,
    /// Fração das linhas do PresentMon que casaram.
    pub casamento: f64,
    /// Fração dos quadros do simulador que o PresentMon viu.
    pub cobertura: f64,
    pub juncao: Juncao,
    /// Fração das linhas na janela com `SyncInterval = 0`; `None` sem a
    /// coluna.
    pub sem_vsync: Option<f64>,
    /// Fração das linhas na janela com `AllowsTearing = 1`; `None` sem a
    /// coluna.
    pub tearing: Option<f64>,
}

/// Recorta a janela medida, casa as linhas com os quadros do simulador e
/// calcula frametime, CPU→tela e entrada→tela.
pub fn medir(linhas: &[Linha], quadros: &[(i64, i64)], r: &Resumo) -> Result<Medida, String> {
    let ms = r.qpc_freq as f64 / 1000.0;
    let tol = (TOLERANCIA_MS * ms).round() as i64;
    let janela: Vec<&Linha> = linhas
        .iter()
        .filter(|l| l.cpu_inicio >= r.qpc_t0 - tol && l.cpu_inicio < r.qpc_fim - tol)
        .collect();
    let quadros: Vec<(i64, i64)> = quadros
        .iter()
        .copied()
        .filter(|(i, _)| *i >= r.qpc_t0 && *i < r.qpc_fim)
        .collect();
    if quadros.is_empty() {
        return Err("o simulador não gravou quadros na janela medida".into());
    }

    // Junção pelo tempo; se não fechar (o Vulkan registra o fim do Present
    // com atraso variável), pela ordem dos quadros.
    let (pares, juncao) = match casar_por_tempo(&janela, &quadros, tol) {
        p if suficiente(&p, janela.len(), quadros.len()) => (p, Juncao::Tempo),
        por_tempo => match casar_por_ordem(&janela, &quadros, ms) {
            Some(p) if suficiente(&p, janela.len(), quadros.len()) => (p, Juncao::Ordem),
            _ => (por_tempo, Juncao::Tempo),
        },
    };
    let casadas = pares.iter().filter(|p| p.is_some()).count();
    let casamento = casadas as f64 / janela.len().max(1) as f64;
    let cobertura = casadas as f64 / quadros.len() as f64;
    if !suficiente(&pares, janela.len(), quadros.len()) {
        return Err(format!(
            "junção com o PresentMon falhou: {:.1}% das linhas casaram e {:.1}% dos quadros foram vistos (mínimo {:.0}%)",
            casamento * 100.0,
            cobertura * 100.0,
            CASAMENTO_MINIMO * 100.0
        ));
    }
    let tela_do_quadro: Vec<Option<Option<i64>>> =
        pares.iter().map(|p| p.map(|i| janela[i].tela)).collect();

    // Quadro não exibido (ou sem par): a entrada aparece no próximo exibido.
    let mut d: Vec<Option<i64>> = vec![None; quadros.len()];
    let mut proximo: Option<i64> = None;
    for k in (0..quadros.len()).rev() {
        if let Some(Some(t)) = tela_do_quadro[k] {
            proximo = Some(t);
        }
        d[k] = proximo;
    }

    let (mut soma, mut peso) = (0.0f64, 0.0f64);
    let mut grade = Vec::new();
    let passo = PASSO_GRADE_MS * ms;
    let mut proxima_entrada = quadros[0].1 as f64;
    for k in 1..quadros.len() {
        let (a0, a1) = (quadros[k - 1].1 as f64, quadros[k].1 as f64);
        let Some(dk) = d[k].map(|x| x as f64) else {
            break;
        };
        let delta = a1 - a0;
        if delta <= 0.0 {
            continue;
        }
        soma += delta * (dk - a1 + delta / 2.0);
        peso += delta;
        while proxima_entrada <= a1 {
            if proxima_entrada > a0 {
                grade.push((dk - proxima_entrada) / ms);
            }
            proxima_entrada += passo;
        }
    }
    grade.sort_by(f64::total_cmp);

    let mut modos: BTreeMap<&str, usize> = BTreeMap::new();
    for l in &janela {
        *modos.entry(l.modo.as_str()).or_default() += 1;
    }
    let fracao = |f: fn(&Linha) -> Option<bool>| {
        let v: Vec<bool> = janela.iter().filter_map(|l| f(l)).collect();
        (!v.is_empty()).then(|| v.iter().filter(|x| **x).count() as f64 / v.len() as f64)
    };
    Ok(Medida {
        ft: janela.iter().filter_map(|l| l.ft).collect(),
        tela: janela
            .iter()
            .filter_map(|l| l.tela.map(|t| (t - l.cpu_inicio) as f64 / ms))
            .filter(|x| *x > 0.0)
            .collect(),
        entrada_media: (peso > 0.0).then(|| soma / peso / ms),
        entrada_p99: (!grade.is_empty()).then(|| {
            let i = ((0.99 * grade.len() as f64).ceil() as usize).clamp(1, grade.len());
            grade[i - 1]
        }),
        modo: modos
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(m, _)| m.to_owned())
            .unwrap_or_default(),
        casamento,
        cobertura,
        juncao,
        sem_vsync: fracao(|l| l.sync.map(|s| s == 0)),
        tearing: fracao(|l| l.tearing),
    })
}

/// O que a trava compara de fora da sessão: o Hz do monitor no começo do
/// comando (`meta.json`) e no fim da sessão.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Trava {
    pub hz_meta: Option<u32>,
    pub hz_fim: Option<u32>,
}

fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

/// Trava de validade da sessão (PRD §3.4); a junção já foi conferida por
/// [`medir`]. `Err` diz o motivo da recusa.
pub fn validar(m: &Medida, r: &Resumo, t: &Trava) -> Result<(), String> {
    if let Some(s) = m.sem_vsync.filter(|s| *s < SEM_VSYNC_MINIMO) {
        return Err(format!(
            "V-Sync: só {} das linhas com SyncInterval 0 (mínimo {})",
            pct(s),
            pct(SEM_VSYNC_MINIMO)
        ));
    }
    if !r.legado {
        if let Some(x) = m.tearing.filter(|x| *x < TEARING_MINIMO) {
            return Err(format!(
                "sem tearing: só {} das linhas com AllowsTearing 1 (mínimo {}; não é Immediate)",
                pct(x),
                pct(TEARING_MINIMO)
            ));
        }
    }
    if let Some(p) = r.primeiro_plano.filter(|p| *p < PRIMEIRO_PLANO_MINIMO) {
        return Err(format!(
            "o simulador ficou em primeiro plano em só {:.2} do tempo (mínimo {PRIMEIRO_PLANO_MINIMO:.2})",
            p
        ));
    }
    if let (Some(a), Some(b)) = (t.hz_meta, t.hz_fim) {
        if a != b {
            return Err(format!(
                "o monitor mudou de {a} Hz para {b} Hz durante a execução"
            ));
        }
    }
    Ok(())
}

/// Como as linhas do PresentMon foram casadas com os quadros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Juncao {
    /// Pelo início do quadro (tolerância de 0,2 ms).
    Tempo,
    /// Pela ordem, com o deslocamento que melhor alinha as duas sequências.
    Ordem,
}

/// Para cada quadro, a linha do PresentMon casada com ele.
type Pares = Vec<Option<usize>>;

fn suficiente(p: &Pares, linhas: usize, quadros: usize) -> bool {
    let n = p.iter().filter(|x| x.is_some()).count() as f64;
    n / linhas.max(1) as f64 >= CASAMENTO_MINIMO && n / quadros.max(1) as f64 >= COBERTURA_MINIMA
}

/// Cada linha procura o quadro com o início mais perto, dentro de `tol`.
fn casar_por_tempo(janela: &[&Linha], quadros: &[(i64, i64)], tol: i64) -> Pares {
    let mut pares: Pares = vec![None; quadros.len()];
    let mut j = 0;
    for (i, l) in janela.iter().enumerate() {
        while j + 1 < quadros.len()
            && (quadros[j + 1].0 - l.cpu_inicio).abs() <= (quadros[j].0 - l.cpu_inicio).abs()
        {
            j += 1;
        }
        if (quadros[j].0 - l.cpu_inicio).abs() <= tol && pares[j].is_none() {
            pares[j] = Some(i);
        }
    }
    pares
}

/// Atraso máximo aceito entre o quadro do simulador e a linha do PresentMon
/// na junção pela ordem, em ms. No Vulkan o `vkQueuePresentKHR` às vezes
/// volta dezenas de ms depois de o PresentMon registrar o Present.
const ATRASO_MAXIMO_ORDEM_MS: f64 = 50.0;
/// Mediana máxima de |Δ| na junção pela ordem, em ms: acima disso o
/// alinhamento é ambíguo.
const MEDIANA_MAXIMA_ORDEM_MS: f64 = 1.0;
/// Deslocamento máximo, em quadros, entre as duas sequências (as duas
/// começam no t0 do simulador).
const DESLOCAMENTO_MAXIMO: i64 = 2;

/// Junção pela ordem: as duas sequências têm (quase) o mesmo tamanho; o
/// deslocamento que deixa a mediana de |Δ| menor alinha uma com a outra.
/// `None` se os tamanhos diferem demais.
fn casar_por_ordem(janela: &[&Linha], quadros: &[(i64, i64)], ms: f64) -> Option<Pares> {
    let (n, m) = (janela.len() as i64, quadros.len() as i64);
    if n == 0 || (n - m).abs() as f64 > (1.0 - COBERTURA_MINIMA) * m as f64 {
        return None;
    }
    let mediana_delta = |k: i64| -> Option<i64> {
        let mut d: Vec<i64> = (0..n)
            .filter_map(|i| {
                let j = i + k;
                (0..m)
                    .contains(&j)
                    .then(|| (janela[i as usize].cpu_inicio - quadros[j as usize].0).abs())
            })
            .collect();
        if d.len() < (n as usize) / 2 {
            return None;
        }
        d.sort_unstable();
        Some(d[d.len() / 2])
    };
    let (mediana, k) = (-DESLOCAMENTO_MAXIMO..=DESLOCAMENTO_MAXIMO)
        .filter_map(|k| mediana_delta(k).map(|d| (d, k)))
        .min()?;
    if mediana as f64 > MEDIANA_MAXIMA_ORDEM_MS * ms {
        return None;
    }
    let limite = (ATRASO_MAXIMO_ORDEM_MS * ms) as i64;
    let mut pares: Pares = vec![None; quadros.len()];
    for i in 0..n {
        let j = i + k;
        if (0..m).contains(&j)
            && (janela[i as usize].cpu_inicio - quadros[j as usize].0).abs() <= limite
        {
            pares[j as usize] = Some(i as usize);
        }
    }
    Some(pares)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// QPC de 10 MHz: 10 000 tiques por ms.
    const MS: i64 = 10_000;

    fn resumo(t0: i64, fim: i64) -> Resumo {
        Resumo {
            pid: 1,
            qpc_freq: 1000 * MS,
            qpc_t0: t0,
            qpc_fim: fim,
            ..Default::default()
        }
    }

    /// Quadros de 4 ms: leitura da entrada 0,1 ms depois do início, Present
    /// 3 ms depois, tela 2 ms depois do Present.
    fn cena(n: i64, ate_tela_ms: impl Fn(i64) -> Option<f64>) -> (Vec<Linha>, Vec<(i64, i64)>) {
        let mut linhas = Vec::new();
        let mut quadros = Vec::new();
        for k in 0..n {
            let ini = 1_000 * MS + k * 4 * MS;
            quadros.push((ini + 5, ini + MS / 10));
            let present = ini + 3 * MS;
            linhas.push(Linha {
                cpu_inicio: ini,
                present,
                tela: ate_tela_ms(k).map(|x| present + (x * MS as f64) as i64),
                ft: Some(4.0),
                modo: "Hardware: Independent Flip".into(),
                sync: Some(0),
                tearing: Some(true),
            });
        }
        (linhas, quadros)
    }

    #[test]
    fn csv_com_qpc() {
        let csv = "\u{feff}Application,PresentMode,TimeInQPC,MsBetweenPresents,MsUntilDisplayed,CPUStartQPC\n\
                   a.exe,Hardware: Independent Flip,1030000,4.0,2.0,1000000\n\
                   a.exe,Hardware: Independent Flip,1070000,4.0,NA,1040000\n";
        let l = ler_csv(csv, 1000 * MS).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].tela, Some(1_050_000));
        assert_eq!(l[1].tela, None);
        assert!(ler_csv("TimeInMs,MsBetweenPresents\n1,2\n", 1000 * MS).is_err());
    }

    #[test]
    fn entrada_ate_a_tela_com_ritmo_constante() {
        let (linhas, quadros) = cena(1000, |_| Some(2.0));
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        let m = medir(&linhas, &quadros, &r).unwrap();
        assert_eq!(m.casamento, 1.0);
        // Da leitura até a tela: 2,9 ms + 3 − 0,1 … = (3 + 2 − 0,1) = 4,9 ms;
        // mais meio quadro de espera média (2 ms): 6,9 ms.
        assert!((m.entrada_media.unwrap() - 6.9).abs() < 0.01, "{m:?}");
        // Pior caso: entrada logo depois de uma leitura, 4 + 4,9 ms.
        assert!((m.entrada_p99.unwrap() - 8.9).abs() < 0.3);
        // CPU→tela: 3 + 2 ms.
        assert!(m.tela.iter().all(|x| (x - 5.0).abs() < 1e-9));
    }

    #[test]
    fn quadro_nao_exibido_empurra_a_entrada_para_o_proximo() {
        let (linhas, quadros) = cena(1000, |k| (k % 2 == 0).then_some(2.0));
        let (sempre, _) = cena(1000, |_| Some(2.0));
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        let pulando = medir(&linhas, &quadros, &r).unwrap();
        let normal = medir(&sempre, &quadros, &r).unwrap();
        assert!(pulando.entrada_media.unwrap() > normal.entrada_media.unwrap() + 1.0);
        assert_eq!(pulando.tela.len(), 500);
    }

    #[test]
    fn engasgo_pesa_pelo_intervalo() {
        // Um quadro de 400 ms no meio de quadros de 4 ms: a média simples por
        // quadro mal muda (≈ 7,9 ms), a ponderada pelo intervalo vai a ≈ 73 ms.
        let (mut linhas, mut quadros) = cena(200, |_| Some(2.0));
        for k in 100..200 {
            quadros[k].0 += 396 * MS;
            quadros[k].1 += 396 * MS;
            linhas[k].cpu_inicio += 396 * MS;
            linhas[k].present += 396 * MS;
            linhas[k].tela = linhas[k].tela.map(|t| t + 396 * MS);
        }
        let r = resumo(quadros[0].0, quadros[199].0 + 4 * MS);
        let m = medir(&linhas, &quadros, &r).unwrap();
        let media = m.entrada_media.unwrap();
        assert!((media - 73.3).abs() < 0.5, "{media}");
    }

    #[test]
    fn juncao_ruim_e_erro() {
        let (mut linhas, quadros) = cena(1000, |_| Some(2.0));
        // Todas as linhas meio quadro (2 ms) fora: ambíguo, não casa.
        for l in linhas.iter_mut() {
            l.cpu_inicio += 2 * MS;
        }
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        assert!(medir(&linhas, &quadros, &r).is_err());
    }

    #[test]
    fn atraso_variavel_casa_pela_ordem() {
        // Como no Vulkan: o fim do Present chega ao PresentMon até 0,9 ms
        // depois, variando de quadro a quadro.
        let (mut linhas, quadros) = cena(1000, |_| Some(2.0));
        for (k, l) in linhas.iter_mut().enumerate() {
            l.cpu_inicio += (k as i64 % 10) * MS / 10;
        }
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        let m = medir(&linhas, &quadros, &r).unwrap();
        assert_eq!(m.juncao, Juncao::Ordem);
        assert_eq!(m.casamento, 1.0);
        assert!((m.entrada_media.unwrap() - 6.9).abs() < 0.01);
    }

    #[test]
    fn eventos_perdidos_sao_erro() {
        let (linhas, quadros) = cena(1000, |_| Some(2.0));
        let poucas: Vec<Linha> = linhas.into_iter().take(900).collect();
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        assert!(medir(&poucas, &quadros, &r).is_err());
    }

    #[test]
    fn recorta_a_janela() {
        let (linhas, quadros) = cena(1000, |_| Some(2.0));
        // Só os quadros 100..900.
        let r = resumo(quadros[100].0, quadros[900].0);
        let m = medir(&linhas, &quadros, &r).unwrap();
        assert_eq!(m.ft.len(), 800);
    }

    #[test]
    fn resumo_do_simulador() {
        let r = Resumo::de_json(
            r#"{"api":"dx11","inicio_ms":22.3,"pid":7,"exe":"nvt-sim-jogo.exe","prioridade":128,"recursos_jogo":false,"qpc_freq":10000000,"qpc_t0":5,"qpc_fim":9}"#,
        )
        .unwrap();
        assert_eq!(r.pid, 7);
        assert_eq!(r.prioridade, Some(128));
        assert_eq!(r.exe, "nvt-sim-jogo.exe");
        assert!(Resumo::de_json(r#"{"api":"dx11"}"#).is_err());
    }

    const RESUMO_BEVY: &str = include_str!("../../nvt-cena/contrato/resumo-bevy.json");
    const QUADROS_BEVY: &str = include_str!("../../nvt-cena/contrato/exemplo.quadros");

    #[test]
    fn resumo_do_bevy() {
        let r = Resumo::de_json(RESUMO_BEVY).unwrap();
        assert_eq!(r.pid, 4242);
        assert_eq!(r.qpc_freq, 10_000_000);
        assert_eq!(r.qpc_t0, 123_456_789);
        assert_eq!(r.qpc_fim, 243_456_789);
        assert_eq!(r.exe, "nvt-bevy.exe");
        assert_eq!(r.prioridade, Some(32));
        assert_eq!(r.recursos_jogo, Some(false));
        assert_eq!(r.primeiro_plano, Some(1.0));
        assert_eq!(r.inicio_ms, Some(812.4));
        assert_eq!(r.hz, Some(240));
        assert!(!r.legado);
    }

    #[test]
    fn quadros_do_bevy() {
        let q = ler_quadros(QUADROS_BEVY).unwrap();
        assert_eq!(q.len(), 5);
        assert!(q.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
        assert!(q.iter().all(|(i, a)| i < a));
    }

    const CAB: &str = "Application,SyncInterval,AllowsTearing,PresentMode,TimeInQPC,MsBetweenPresents,MsUntilDisplayed,CPUStartQPC\n";

    #[test]
    fn csv_com_sync_e_tearing() {
        let csv = format!(
            "{CAB}a.exe,0,1,Hardware: Legacy Flip,1030000,4.0,2.0,1000000\n\
             a.exe,1,0,Composed: Flip,1070000,4.0,2.0,1040000\n\
             a.exe,NA,NA,Composed: Flip,1110000,4.0,2.0,1080000\n"
        );
        let l = ler_csv(&csv, 1000 * MS).unwrap();
        assert_eq!((l[0].sync, l[0].tearing), (Some(0), Some(true)));
        assert_eq!((l[1].sync, l[1].tearing), (Some(1), Some(false)));
        assert_eq!((l[2].sync, l[2].tearing), (None, None));
        let antigo = "Application,PresentMode,TimeInQPC,MsBetweenPresents,MsUntilDisplayed,CPUStartQPC\n\
                      a.exe,Hardware: Independent Flip,1030000,4.0,2.0,1000000\n";
        let l = ler_csv(antigo, 1000 * MS).unwrap();
        assert_eq!((l[0].sync, l[0].tearing), (None, None));
    }

    /// Mede 1000 quadros com cada linha do PresentMon passada por `alterar`.
    fn medida_com(alterar: impl Fn(usize, &mut Linha)) -> (Medida, Resumo) {
        let (mut linhas, quadros) = cena(1000, |_| Some(2.0));
        for (k, l) in linhas.iter_mut().enumerate() {
            alterar(k, l);
        }
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        (medir(&linhas, &quadros, &r).unwrap(), r)
    }

    #[test]
    fn vsync_e_erro() {
        let (m, r) = medida_com(|k, l| {
            if k % 100 < 3 {
                l.sync = Some(1);
            }
        });
        assert!((m.sem_vsync.unwrap() - 0.97).abs() < 1e-9);
        assert!(validar(&m, &r, &Trava::default()).is_err());
        let (m, r) = medida_com(|k, l| {
            if k % 100 == 0 {
                l.sync = Some(1);
            }
        });
        assert!((m.sem_vsync.unwrap() - 0.99).abs() < 1e-9);
        assert_eq!(validar(&m, &r, &Trava::default()), Ok(()));
    }

    #[test]
    fn sem_tearing_e_erro() {
        let (m, mut r) = medida_com(|k, l| {
            if k % 100 < 3 {
                l.tearing = Some(false);
            }
        });
        assert_eq!(m.sem_vsync, Some(1.0));
        assert!((m.tearing.unwrap() - 0.97).abs() < 1e-9);
        assert!(validar(&m, &r, &Trava::default()).is_err());
        // Cenário legado (blt): sem tearing por construção.
        r.legado = true;
        assert_eq!(validar(&m, &r, &Trava::default()), Ok(()));
    }

    #[test]
    fn primeiro_plano_baixo_e_erro() {
        let (m, mut r) = medida_com(|_, _| {});
        r.primeiro_plano = Some(0.85);
        assert!(validar(&m, &r, &Trava::default()).is_err());
        r.primeiro_plano = Some(0.9);
        assert_eq!(validar(&m, &r, &Trava::default()), Ok(()));
        // Resumo antigo, sem o campo: sem checagem.
        r.primeiro_plano = None;
        assert_eq!(validar(&m, &r, &Trava::default()), Ok(()));
    }

    #[test]
    fn hz_mudou_e_erro() {
        let (m, r) = medida_com(|_, _| {});
        let t = |a, b| Trava {
            hz_meta: a,
            hz_fim: b,
        };
        assert!(validar(&m, &r, &t(Some(240), Some(144))).is_err());
        assert_eq!(validar(&m, &r, &t(Some(240), Some(240))), Ok(()));
        assert_eq!(validar(&m, &r, &t(None, Some(144))), Ok(()));
    }

    #[test]
    fn csv_antigo_sem_sync_passa() {
        let (m, r) = medida_com(|_, l| {
            l.sync = None;
            l.tearing = None;
        });
        assert_eq!((m.sem_vsync, m.tearing), (None, None));
        assert_eq!(validar(&m, &r, &Trava::default()), Ok(()));
    }

    #[test]
    fn juncao_bevy_vulkan() {
        // O Bevy registra o início logo depois do Present: 0,06–0,14 ms
        // depois do CPUStartQPC do PresentMon.
        let (mut linhas, quadros) = cena(1000, |_| Some(2.0));
        for (k, l) in linhas.iter_mut().enumerate() {
            l.cpu_inicio = quadros[k].0 - (6 + (k as i64 % 9)) * MS / 100;
        }
        let r = resumo(quadros[0].0, quadros[999].0 + 4 * MS);
        let m = medir(&linhas, &quadros, &r).unwrap();
        assert_eq!(m.juncao, Juncao::Tempo);
        assert_eq!(m.casamento, 1.0);
        assert_eq!(m.cobertura, 1.0);
    }
}

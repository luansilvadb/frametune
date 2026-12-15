//! Propostas de regra e decisão conjunta.
//!
//! - **`auto`** (M13, PRD D6): só a proposta, em `promocao.toml` da execução.
//!   O `auto` nunca grava em `regras/`.
//! - **`decidir`** (M7, PRD §6.4): junta execuções com as APIs declaradas
//!   (cada uma decisiva no simulador dela), decide por candidato e, com
//!   `--aplicar`, grava em `regras/` só Promover e os efeitos de rejulgamento
//!   (§6.2). Gatilhos de consulta (`CONSULTAR`) e ajustes do Windows sem
//!   `[[sistema]]` no catálogo (`PROMOVER-WINDOWS`) nunca são gravados.
//! - **Evidência** (M6): cita cada execução (id, simulador, APIs contadas,
//!   GPU, driver, cena, Hz e sha das regras) e os ganhos medidos.
//! - **Sem piora**: o `decidir` acrescenta, a cada candidato, a linha
//!   `sem piora: sim | não (métrica e API) | indeterminado (motivo)`
//!   ([`relatorio::SemPiora`]), pela regra de piora de sempre e sem rodada de
//!   confirmação, e a grava em `decisoes-conjuntas.json` (campo `sem_piora`).
//!   Não muda a decisão nem o que o `--aplicar` grava em `regras/`: a regra
//!   que entra por fonte oficial mais medição sem piora é escrita à mão.
//! - **Rodada limítrofe** (M18, PRD §6.6): o `decidir` lê a rodada de cada
//!   estrato das subpastas `limitrofe/` e `limitrofe-confirmacao/` da mesma
//!   execução declarada para aquela API (rodada sem a descoberta → recusa).
//!   Promover que entrou por ela leva `rodada = "limitrofe"` em
//!   `decisoes*.json`, na proposta e na evidência (Δ e p da rodada e da
//!   confirmação); `LIMÍTROFE` (rodada não concluída) nunca é aplicado; a
//!   seção "Tendências" lista o que não chegou à regra.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::auto::{self, Decidido};
use crate::candidatos::{self, AjusteWindows, ModeloRegra, ModeloSetting};
use crate::estatistica::{ALFA_CONFIRMA, ALFA_DESCOBERTA};
use crate::relatorio::{self, Decisao, Efeito, EfeitoDeEstrato, SemPiora};
use crate::sim::Simulador;

/// Executáveis de nome genérico na base de jogos (`regras/jogos.toml`):
/// enquanto estiverem lá, promover prioridade de CPU por IFEO é consulta.
pub const EXES_GENERICOS: &[&str] = &["cod.exe", "Discovery.exe"];
const SETTINGS_TOML: &str = "regras/settings.toml";
const BASE_TOML: &str = "regras/base.toml";
const JOGOS_TOML: &str = "regras/jogos.toml";

fn aspas(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Bloco `[[regra]]` de um modelo, com a evidência dada.
pub fn bloco(m: &ModeloRegra, evidencia: &str) -> String {
    let mut t = String::new();
    let _ = writeln!(t, "[[regra]]");
    let _ = writeln!(t, "id = {}", aspas(m.id));
    let _ = writeln!(t, "descricao = {}", aspas(m.descricao));
    let _ = writeln!(t, "status = \"estavel\"");
    let _ = writeln!(t, "escopo = {}", aspas(m.escopo));
    let _ = writeln!(t, "impacto_visual = {}", aspas(m.impacto_visual));
    let _ = writeln!(t, "prioridade = 50");
    let _ = writeln!(t, "motivo = {}", aspas(m.motivo));
    let _ = writeln!(t, "evidencia = {}", aspas(evidencia));
    if !m.quando.is_empty() {
        let _ = writeln!(t, "\n[regra.quando]");
        for (k, v) in m.quando {
            let _ = writeln!(t, "{k} = {v}");
        }
    }
    let _ = writeln!(t, "\n[regra.aplicar]");
    for (k, v) in m.aplicar {
        let _ = writeln!(t, "{k} = {}", aspas(v));
    }
    t
}

/// Bloco `[[setting]]` de uma setting nova do catálogo.
pub fn bloco_setting(s: &ModeloSetting) -> String {
    let valores: Vec<String> = s
        .valores
        .iter()
        .map(|(n, v)| format!("{n} = {v}"))
        .collect();
    format!(
        "[[setting]]\nnome = {}\nid = 0x{:08X}\ndescricao = {}\nvalores = {{ {} }}\n",
        aspas(s.nome),
        s.id,
        aspas(s.descricao),
        valores.join(", ")
    )
}

/// `texto` sem o bloco `[[regra]]` de id `id` (e as linhas em branco que
/// sobrarem). `None` se a regra não está lá.
pub fn sem_regra(texto: &str, id: &str) -> Option<String> {
    let linhas: Vec<&str> = texto.lines().collect();
    let (inicio, fim) = limites_da_regra(&linhas, id)?;
    let mut v: Vec<&str> = linhas[..inicio].to_vec();
    while v.last().is_some_and(|l| l.trim().is_empty()) {
        v.pop();
    }
    let resto = &linhas[fim..];
    if !resto.is_empty() {
        v.push("");
    }
    v.extend_from_slice(resto);
    let mut t = v.join("\n");
    t.push('\n');
    Some(t)
}

/// Linhas `[início, fim)` do bloco `[[regra]]` de id `id`.
fn limites_da_regra(linhas: &[&str], id: &str) -> Option<(usize, usize)> {
    let alvo = format!("id = {}", aspas(id));
    let i_id = linhas.iter().position(|l| l.trim() == alvo)?;
    let inicio = (0..=i_id)
        .rev()
        .find(|&i| linhas[i].trim() == "[[regra]]")?;
    let fim = (i_id + 1..linhas.len())
        .find(|&i| {
            let l = linhas[i].trim();
            l == "[[regra]]" || l.starts_with("# ──")
        })
        .unwrap_or(linhas.len());
    Some((inicio, fim))
}

/// `texto` com o bloco no fim.
pub fn com_regra(texto: &str, bloco: &str) -> String {
    let mut t = texto.trim_end().to_owned();
    t.push_str("\n\n");
    t.push_str(bloco);
    t
}

/// A regra `id` está no texto de `regras/base.toml`?
fn tem_regra(texto: &str, id: &str) -> bool {
    let alvo = format!("id = {}", aspas(id));
    texto.lines().any(|l| l.trim() == alvo)
}

/// O catálogo (`regras/settings.toml`) tem um `[[setting]]` ou `[[sistema]]`
/// com este nome?
pub fn no_catalogo(catalogo: &str, nome: &str) -> bool {
    let alvo = format!("nome = {}", aspas(nome));
    catalogo.lines().any(|l| l.trim() == alvo)
}

/// `texto` do catálogo com o `[[setting]]` novo depois do último
/// `[[setting]]` (antes da seção seguinte).
pub fn com_setting(texto: &str, bloco: &str) -> String {
    let linhas: Vec<&str> = texto.lines().collect();
    let Some(ultimo) = linhas.iter().rposition(|l| l.trim() == "[[setting]]") else {
        return com_regra(texto, bloco);
    };
    let mut fim = (ultimo + 1..linhas.len())
        .find(|&i| {
            let l = linhas[i].trim_start();
            l.starts_with("[[") || l.starts_with('#')
        })
        .unwrap_or(linhas.len());
    while fim > ultimo + 1 && linhas[fim - 1].trim().is_empty() {
        fim -= 1;
    }
    let mut v: Vec<String> = linhas[..fim].iter().map(|l| (*l).to_owned()).collect();
    v.push(String::new());
    v.extend(bloco.trim_end().lines().map(str::to_owned));
    v.extend(linhas[fim..].iter().map(|l| (*l).to_owned()));
    let mut t = v.join("\n");
    t.push('\n');
    t
}

/// `texto` com `acrescimo` no fim do campo `campo = "…"` da regra `id`.
/// `None` se a regra ou o campo (numa linha só) não estão lá. Não repete um
/// acréscimo que já está no campo.
pub fn anotar(texto: &str, id: &str, campo: &str, acrescimo: &str) -> Option<String> {
    let linhas: Vec<&str> = texto.lines().collect();
    let (inicio, fim) = limites_da_regra(&linhas, id)?;
    let prefixo = format!("{campo} = \"");
    let i = (inicio..fim).find(|&i| {
        let l = linhas[i].trim();
        l.starts_with(&prefixo) && l.ends_with('"') && l.len() > prefixo.len()
    })?;
    let escapado = acrescimo.replace('\\', "\\\\").replace('"', "\\\"");
    let atual = linhas[i].trim_end();
    let nova = if atual.contains(&escapado) {
        atual.to_owned()
    } else {
        format!("{} {escapado}\"", &atual[..atual.len() - 1])
    };
    let mut v: Vec<String> = linhas.iter().map(|l| (*l).to_owned()).collect();
    v[i] = nova;
    let mut t = v.join("\n");
    t.push('\n');
    Some(t)
}

fn formatar_delta(d: f64) -> String {
    format!("{d:+.1}%").replace('.', ",")
}

/// Uma execução declarada (`<execução>:<apis>`) ou a do `auto`.
#[derive(Debug, Clone, PartialEq)]
pub struct Declarada {
    pub id: String,
    pub pasta: PathBuf,
    pub meta: Value,
    /// APIs que contam na decisão.
    pub apis: Vec<String>,
}

impl Declarada {
    fn sim(&self) -> Simulador {
        Simulador::do_meta(&self.meta).unwrap_or_default()
    }

    fn texto(&self, k: &str) -> &str {
        self.meta.get(k).and_then(Value::as_str).unwrap_or("?")
    }
}

/// Lê `<execução>:<apis>`: a execução é uma pasta ou um id em
/// `local/medicao/execucoes/`.
fn ler_declarada(arg: &str) -> Result<Declarada, String> {
    let (exec, apis) = arg
        .rsplit_once(':')
        .filter(|(e, a)| !e.is_empty() && !a.is_empty())
        .ok_or_else(|| {
            format!("“{arg}”: use <execução>:<apis>, ex.: 20261206-010203:dx12,vulkan")
        })?;
    let pasta = if Path::new(exec).is_dir() {
        PathBuf::from(exec)
    } else {
        auto::execucoes().join(exec)
    };
    let meta = relatorio::ler_meta(&pasta)
        .ok_or_else(|| format!("{}: sem meta.json legível", pasta.display()))?;
    let id = pasta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| exec.to_owned());
    Ok(Declarada {
        id,
        pasta,
        meta,
        apis: apis.split(',').map(|a| a.trim().to_owned()).collect(),
    })
}

fn curto(s: &str) -> &str {
    s.get(..12).unwrap_or(s)
}

/// Ganhos medidos de um candidato promovido.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ganhos {
    /// Da descoberta, nos estratos com melhora pelo caminho normal.
    pub normais: Vec<String>,
    /// Entrou pela rodada limítrofe (alguma `MelhoraLimitrofe`, PRD §6.6)?
    pub pela_limitrofe: bool,
    /// Δ e p da rodada limítrofe e da confirmação dela, por estrato.
    pub limitrofe: Vec<String>,
}

/// Evidência de uma regra: cada execução (id, simulador, APIs contadas, GPU,
/// driver, cena, Hz e sha das regras), o critério e os ganhos; quem entrou
/// pela rodada limítrofe diz isso, com o critério dela e Δ e p da rodada e da
/// confirmação por estrato.
pub fn evidencia(execs: &[Declarada], ganhos: &Ganhos, decisao: Option<&str>) -> String {
    let lista: Vec<String> = execs
        .iter()
        .map(|d| {
            let hz =
                auto::hz_do_meta(&d.meta).map_or_else(|| "Hz ?".to_owned(), |h| format!("{h} Hz"));
            let regras = auto::sha_regras(&d.meta).map_or_else(
                || "regras sem sha".to_owned(),
                |(s, b)| format!("regras base {} settings {}", curto(b), curto(s)),
            );
            format!(
                "{} ({}, APIs {}; {}, driver {}; cena “{}”; {hz}; {regras})",
                d.id,
                d.sim().nome(),
                d.apis.join(" e "),
                d.texto("gpu"),
                d.texto("driver"),
                d.texto("cena"),
            )
        })
        .collect();
    let uteis = execs
        .first()
        .and_then(|d| d.meta.get("uteis")?.as_u64())
        .unwrap_or(0);
    let mut t = format!(
        "nvt-medir{}, {} {}: {}. {} sessões de {uteis} s por lado, teste U exato (p ≤ 1/70) e confirmação em sessões novas (p ≤ 1/20).",
        decisao.map(|i| format!(" decidir {i}")).unwrap_or_default(),
        execs.len(),
        if execs.len() == 1 {
            "execução"
        } else {
            "execuções"
        },
        lista.join("; "),
        relatorio::MIN_SESSOES,
    );
    if !ganhos.normais.is_empty() {
        let _ = write!(t, " Ganhos: {}.", ganhos.normais.join("; "));
    }
    if ganhos.pela_limitrofe {
        let _ = write!(t, " Entrou pela {}", relatorio::criterio_limitrofe());
        if ganhos.limitrofe.is_empty() {
            t.push('.');
        } else {
            let _ = write!(t, ": {}.", ganhos.limitrofe.join("; "));
        }
    }
    t
}

/// Δ e p da rodada limítrofe e da confirmação dela, nos estratos das APIs
/// declaradas em que o candidato teve `MelhoraLimitrofe` (no grupo dela, com
/// a máscara da execução).
fn ganhos_limitrofe(
    d: &Declarada,
    av: &relatorio::Avaliacao,
    candidato: &str,
) -> Result<Vec<String>, String> {
    let mascara = relatorio::mascara_do_meta(&d.meta);
    let mut v = Vec::new();
    let Some(efeitos) = av.efeitos.get(candidato) else {
        return Ok(v);
    };
    for (cenario, api, p) in relatorio::pastas_estratos(&d.pasta) {
        if !d.apis.contains(&api) {
            continue;
        }
        let estrato = format!("{cenario}/{api}");
        let Some(g) = efeitos.iter().find_map(|(s, e)| match e {
            Efeito::MelhoraLimitrofe(g) if *s == estrato => Some(*g),
            _ => None,
        }) else {
            continue;
        };
        let fora = relatorio::fora_na_api(&mascara, &api);
        let mut partes = Vec::new();
        for (sub, nome, alfa) in [
            (relatorio::LIMITROFE, "rodada", ALFA_DESCOBERTA),
            (
                relatorio::LIMITROFE_CONFIRMACAO,
                "confirmação",
                ALFA_CONFIRMA,
            ),
        ] {
            let s = relatorio::sessoes(&p.join(sub))?;
            let (Some(b), Some(c)) = (s.get("base"), s.get(candidato)) else {
                continue;
            };
            let m = relatorio::melhoras_no_grupo(
                (b, c),
                alfa,
                relatorio::GANHO_MINIMO_LIMITROFE_PCT,
                g,
                &fora,
            );
            let lista: Vec<String> = m
                .iter()
                .map(|(n, delta, pv)| {
                    format!(
                        "{n} {} ({})",
                        formatar_delta(*delta),
                        relatorio::formatar_p(*pv)
                    )
                })
                .collect();
            partes.push(format!("{nome} {}", lista.join(", ")));
        }
        v.push(format!("{}/{estrato}: {}", d.id, partes.join("; ")));
    }
    Ok(v)
}

/// Ganhos medidos de um candidato numa execução, nas APIs declaradas e nos
/// estratos em que ele melhorou (com a máscara da execução).
fn ganhos(d: &Declarada, candidato: &str) -> Result<Vec<String>, String> {
    let mascara = relatorio::mascara_do_meta(&d.meta);
    let mut v = Vec::new();
    for (cenario, api, p) in relatorio::pastas_estratos(&d.pasta) {
        if !d.apis.contains(&api) {
            continue;
        }
        let fora = relatorio::fora_na_api(&mascara, &api);
        let g = relatorio::sessoes(&p)?;
        let (Some(base), Some(cand)) = (g.get("base"), g.get(candidato)) else {
            continue;
        };
        if !matches!(
            relatorio::efeito_mascarado(base, cand, ALFA_DESCOBERTA, &fora),
            Efeito::Melhora(_)
        ) {
            continue;
        }
        let m = relatorio::melhoras(base, cand, &fora);
        if !m.is_empty() {
            let lista: Vec<String> = m
                .iter()
                .map(|(n, d)| format!("{n} {}", formatar_delta(*d)))
                .collect();
            v.push(format!("{}/{cenario}/{api}: {}", d.id, lista.join(", ")));
        }
    }
    Ok(v)
}

/// A execução do `auto` como declarada: as APIs medidas que são decisivas
/// no simulador dela.
fn declarada_do_auto(execucao: &Path) -> Declarada {
    let meta = relatorio::ler_meta(execucao).unwrap_or_default();
    let sim = Simulador::do_meta(&meta).unwrap_or_default();
    let medidas: Vec<String> = meta
        .get("apis")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(str::to_owned))
        .collect();
    Declarada {
        id: execucao
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        pasta: execucao.to_owned(),
        apis: sim
            .apis_decisivas()
            .iter()
            .filter(|a| medidas.iter().any(|m| m == *a))
            .map(|a| a.to_string())
            .collect(),
        meta,
    }
}

/// Proposta do `auto`: `promocao.toml` na execução, nunca em `regras/`.
/// Devolve o texto para o relatório.
pub fn gerar(execucao: &Path, decisoes: &BTreeMap<String, Decisao>) -> Result<String, String> {
    let d = declarada_do_auto(execucao);
    let comando = format!(
        "nvt-medir decidir {}:{} [<outra execução>:<apis>] --aplicar",
        d.id,
        d.apis.join(",")
    );
    let mut toml = format!(
        "# Proposta desta execução do nvt-medir auto (nada foi gravado em regras/).\n\
         # Decida juntando as APIs decisivas de cada simulador:\n#   {comando}\n"
    );
    let mut t = String::from("\n══ proposta (nada gravado em regras/) ══\n");
    let mut alguma = false;
    let av = relatorio::avaliar(execucao)?;
    for (nome, dec) in decisoes {
        // Compostos nunca viram proposta (validação cumulativa).
        if *dec != Decisao::Promover || candidatos::eh_composto(nome) {
            continue;
        }
        let Some(c) = candidatos::candidato(nome) else {
            continue;
        };
        alguma = true;
        let efeitos: Vec<Efeito> = av
            .efeitos
            .get(nome)
            .into_iter()
            .flatten()
            .map(|(_, e)| *e)
            .collect();
        let rodada = relatorio::rodada(*dec, &efeitos);
        let (marca, pela) = (marca(rodada), pela(rodada));
        if let Some(r) = c.rejulga {
            let _ = writeln!(
                toml,
                "{marca}\n# tirar a regra `{r}` (sem ela ficou melhor: `{nome}`)"
            );
            let _ = writeln!(t, "{nome}: tirar a regra `{r}`{pela}");
        } else if let Some(m) = c.regra {
            let g = Ganhos {
                normais: ganhos(&d, nome)?,
                pela_limitrofe: rodada.is_some(),
                limitrofe: if rodada.is_some() {
                    ganhos_limitrofe(&d, &av, nome)?
                } else {
                    Vec::new()
                },
            };
            let b = bloco(m, &evidencia(std::slice::from_ref(&d), &g, None));
            toml.push_str(&marca);
            toml.push('\n');
            toml.push_str(&b);
            let _ = writeln!(t, "{nome}: regra `{}` proposta{pela}", m.id);
        } else {
            let _ = writeln!(t, "{nome}: promovido, mas sem modelo de regra.");
        }
    }
    std::fs::write(execucao.join("promocao.toml"), &toml)
        .map_err(|e| format!("promocao.toml: {e}"))?;
    if !alguma {
        t.push_str("nenhuma regra muda.\n");
    } else {
        let _ = writeln!(t, "proposta em promocao.toml; decida com `{comando}`.");
    }
    Ok(t)
}

// ── decidir ─────────────────────────────────────────────────────────────────

/// Recusas do `decidir` (PRD §6.4). Com `validacao` (validação cumulativa,
/// §6.5), execuções com `--base-de` e só com compostos são aceitas.
pub fn validar_declaradas(d: &[Declarada], validacao: bool) -> Result<(), String> {
    let primeira = d
        .first()
        .ok_or("declare ao menos uma execução: <execução>:<apis>")?;
    let mut vistas: BTreeMap<&str, &str> = BTreeMap::new();
    for x in d {
        let sim = Simulador::do_meta(&x.meta).map_err(|e| format!("{}: {e}", x.id))?;
        let medidas: Vec<&str> = x
            .meta
            .get("apis")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        for api in &x.apis {
            if !sim.apis_decisivas().contains(&api.as_str()) {
                return Err(format!(
                    "{}:{api}: o {} não decide {api} (decide {})",
                    x.id,
                    sim.nome(),
                    sim.apis_decisivas().join(", ")
                ));
            }
            if !medidas.contains(&api.as_str()) {
                return Err(format!("{}: não mediu {api}", x.id));
            }
            if let Some(outra) = vistas.insert(api, &x.id) {
                return Err(format!(
                    "{api} declarada em duas execuções ({outra} e {})",
                    x.id
                ));
            }
        }
        if auto::sha_regras(&x.meta).is_none() {
            return Err(format!(
                "{}: sem as regras aplicadas no meta.json (medida antes do ambiente do repositório): meça de novo",
                x.id
            ));
        }
        let cena = x.texto("cena");
        if cena != sim.cena() {
            return Err(format!(
                "{}: cena “{cena}” não é a atual do {} (“{}”)",
                x.id,
                sim.nome(),
                sim.cena()
            ));
        }
        if !validacao {
            if x.meta.get("base_de").is_some_and(|v| !v.is_null()) {
                return Err(format!(
                    "{}: feita com --base-de (serve só à validação: decidir --validacao)",
                    x.id
                ));
            }
            let cands: Vec<&str> = x
                .meta
                .get("candidatos")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !cands.is_empty() && cands.iter().all(|c| candidatos::eh_composto(c)) {
                return Err(format!(
                    "{}: só compostos (serve só à validação: decidir --validacao)",
                    x.id
                ));
            }
        }
    }
    for x in &d[1..] {
        let par = format!("{} e {}", primeira.id, x.id);
        for k in ["gpu", "driver", "capacidades"] {
            if primeira.meta.get(k) != x.meta.get(k) {
                return Err(format!("{par}: {k} diferente"));
            }
        }
        if auto::hz_do_meta(&primeira.meta) != auto::hz_do_meta(&x.meta) {
            return Err(format!("{par}: Hz diferente"));
        }
        if auto::sha_regras(&primeira.meta) != auto::sha_regras(&x.meta) {
            return Err(format!("{par}: regras diferentes (sha)"));
        }
    }
    Ok(())
}

/// Efeitos de uma execução: candidato → [(cenário/api, efeito)].
pub type Efeitos = BTreeMap<String, Vec<(String, Efeito)>>;

/// Decisão conjunta de um candidato.
#[derive(Debug, Clone, PartialEq)]
pub struct Conjunta {
    pub decisao: Decisao,
    /// (execução, cenário/api, efeito), só das APIs declaradas.
    pub efeitos: Vec<(String, String, Efeito)>,
    /// APIs em que o candidato vale e que nenhuma execução declarada cobriu.
    pub faltam: Vec<String>,
}

/// APIs decisivas de todos os simuladores, na ordem.
fn apis_decisivas() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for s in Simulador::TODOS {
        for a in s.apis_decisivas() {
            if !v.contains(a) {
                v.push(a);
            }
        }
    }
    v
}

/// Junta os efeitos das APIs declaradas de cada execução e decide por
/// candidato. API em que o candidato vale e que ninguém cobriu deixa a
/// decisão insuficiente (piora e consulta continuam valendo: mais APIs não
/// as desfazem).
pub fn juntar(entradas: &[(Declarada, Efeitos)]) -> BTreeMap<String, Conjunta> {
    let mut por_cand: BTreeMap<String, Vec<(String, String, Efeito)>> = BTreeMap::new();
    for (d, ef) in entradas {
        for (cand, lista) in ef {
            for (estrato, e) in lista {
                let api = estrato.rsplit('/').next().unwrap_or_default();
                if d.apis.iter().any(|a| a == api) {
                    por_cand.entry(cand.clone()).or_default().push((
                        d.id.clone(),
                        estrato.clone(),
                        *e,
                    ));
                }
            }
        }
    }
    let todas = apis_decisivas();
    por_cand
        .into_iter()
        .map(|(cand, efeitos)| {
            let cobertas: BTreeSet<&str> = efeitos
                .iter()
                .filter_map(|(_, s, _)| s.rsplit('/').next())
                .collect();
            let faltam: Vec<String> = if candidatos::candidato(&cand).is_some() {
                todas
                    .iter()
                    .filter(|a| candidatos::vale_para(&cand, a) && !cobertas.contains(*a))
                    .map(|a| a.to_string())
                    .collect()
            } else {
                Vec::new()
            };
            let e: Vec<Efeito> = efeitos.iter().map(|(_, _, e)| *e).collect();
            let mut decisao = relatorio::decisao(&e);
            if !faltam.is_empty() && matches!(decisao, Decisao::Promover | Decisao::SemEfeito) {
                decisao = Decisao::Insuficiente;
            }
            (
                cand,
                Conjunta {
                    decisao,
                    efeitos,
                    faltam,
                },
            )
        })
        .collect()
}

/// O que piorou, por fase, num estrato (`<cenário>/<api>`) de uma execução
/// declarada; vazio se a execução ou o estrato não estão lá.
fn pioras_declaradas(
    execs: &[Declarada],
    execucao: &str,
    estrato: &str,
    candidato: &str,
) -> Result<Vec<String>, String> {
    let Some(d) = execs.iter().find(|d| d.id == execucao) else {
        return Ok(Vec::new());
    };
    let mascara = relatorio::mascara_do_meta(&d.meta);
    for (cenario, api, pasta) in relatorio::pastas_estratos(&d.pasta) {
        if format!("{cenario}/{api}") == estrato {
            let fora = relatorio::fora_na_api(&mascara, &api);
            return relatorio::pioras_do_estrato(&pasta, candidato, &fora);
        }
    }
    Ok(Vec::new())
}

/// Veredito de “sem piora” de cada candidato da decisão conjunta
/// ([`relatorio::sem_piora`]): a regra de piora de sempre sobre o efeito de
/// cada estrato declarado, com a métrica que piorou lida das sessões da
/// execução, e as APIs que faltam como lacuna. Só lê; não muda a decisão nem
/// o que o `--aplicar` grava em `regras/`.
pub fn vereditos_sem_piora(
    execs: &[Declarada],
    conjuntas: &BTreeMap<String, Conjunta>,
) -> Result<BTreeMap<String, SemPiora>, String> {
    let mut v = BTreeMap::new();
    for (candidato, c) in conjuntas {
        let mut estratos = Vec::new();
        for (execucao, estrato, efeito) in &c.efeitos {
            let pioras = if matches!(efeito, Efeito::Piora(_) | Efeito::Misto(_)) {
                pioras_declaradas(execs, execucao, estrato, candidato)?
            } else {
                Vec::new()
            };
            estratos.push(EfeitoDeEstrato {
                estrato: format!("{execucao}/{estrato}"),
                efeito: *efeito,
                pioras,
            });
        }
        let sem_piora = relatorio::sem_piora(&estratos, &c.faltam, "sessões");
        v.insert(candidato.clone(), sem_piora);
    }
    Ok(v)
}

/// As linhas de cada candidato no `decidir`: os efeitos por estrato, a
/// decisão e, em seguida, o veredito de “sem piora”.
fn texto_decisoes(
    conjuntas: &BTreeMap<String, Conjunta>,
    sem_piora: &BTreeMap<String, SemPiora>,
) -> String {
    let mut t = String::new();
    for (c, j) in conjuntas {
        let lista: Vec<String> = j
            .efeitos
            .iter()
            .map(|(x, s, e)| format!("{x}/{s}: {e}"))
            .collect();
        let falta = if j.faltam.is_empty() {
            String::new()
        } else {
            format!(" (falta {})", j.faltam.join(", "))
        };
        let pela = if relatorio::rodada(j.decisao, &so_efeitos(j)).is_some() {
            " (entrou pela rodada limítrofe)"
        } else {
            ""
        };
        let _ = writeln!(
            t,
            "{c:<30} {}\n{:<30} → {}{falta}{pela}",
            lista.join(" · "),
            "",
            relatorio::texto_decisao(j.decisao, candidatos::rejulga(c))
        );
        if let Some(v) = sem_piora.get(c) {
            let _ = writeln!(t, "{:<30}   {}", "", v.linha());
        }
    }
    t
}

/// Executáveis da base de jogos (`regras/jogos.toml`).
fn exes_da_base(jogos: &str) -> Vec<String> {
    let Ok(v) = toml::from_str::<toml::Value>(jogos) else {
        return Vec::new();
    };
    v.get("jogo")
        .and_then(|j| j.as_array())
        .into_iter()
        .flatten()
        .filter_map(|j| j.get("executaveis")?.as_array())
        .flatten()
        .filter_map(|e| e.as_str().map(str::to_owned))
        .collect()
}

/// Exes genéricos que ainda estão na base de jogos.
pub fn exes_genericos_na_base(jogos: &str) -> Vec<&'static str> {
    let base = exes_da_base(jogos);
    EXES_GENERICOS
        .iter()
        .copied()
        .filter(|g| base.iter().any(|e| e.eq_ignore_ascii_case(g)))
        .collect()
}

/// Gatilho de consulta de uma regra promovida (PRD §6.4): energia ou clock
/// em regra global; prioridade de CPU (IFEO) com exe genérico na base. Chave
/// do Windows fora de `CHAVES_PERMITIDAS` não é gatilho (D7).
pub fn gatilho(m: &ModeloRegra, energia: bool, jogos: &str) -> Option<String> {
    let energia = energia
        || m.aplicar
            .iter()
            .any(|(k, _)| candidatos::SETTINGS_ENERGIA_CLOCK.contains(k));
    if m.escopo == "global" && energia {
        return Some(format!(
            "regra global de energia ou clock (`{}`); sem consulta, só por jogo",
            m.id
        ));
    }
    if m.aplicar.iter().any(|(k, _)| *k == "prioridade_cpu") {
        let g = exes_genericos_na_base(jogos);
        if !g.is_empty() {
            return Some(format!(
                "prioridade de CPU por IFEO com exe de nome genérico na base de jogos ({})",
                g.join(", ")
            ));
        }
    }
    None
}

/// Gatilho de um ajuste do Windows sem `[[sistema]]` (filtro W5): energia ou
/// clock na forma global.
pub fn gatilho_windows(ajustes: &[AjusteWindows], energia: bool) -> Option<String> {
    (energia && ajustes.iter().any(|a| !a.por_exe))
        .then(|| "ajuste do Windows de energia ou clock na forma global (W5)".to_owned())
}

/// Linha `PROMOVER-WINDOWS` com o bloco de motivo e evidência pronto para
/// colar (E5, à mão).
pub fn linha_promover_windows(
    candidato: &str,
    a: &AjusteWindows,
    motivo: &str,
    evidencia: &str,
) -> String {
    format!(
        "PROMOVER-WINDOWS: {}\\{}\\{}{} = {} ({})\n  candidato: {candidato}\n  motivo = {}\n  evidencia = {}",
        a.raiz,
        a.chave,
        a.valor,
        a.item.map(|i| format!(" item {i}")).unwrap_or_default(),
        a.dado,
        if a.por_exe { "por exe" } else { "global" },
        aspas(motivo),
        aspas(evidencia)
    )
}

/// Uma mudança que o `--aplicar` grava em `regras/`. `rodada` =
/// `Some("limitrofe")` quando o Promover entrou pela rodada limítrofe.
#[derive(Debug, Clone, PartialEq)]
pub enum Mudanca {
    /// Regra nova, e o `[[setting]]` (nome, bloco) se a setting é nova.
    Nova {
        candidato: String,
        id: String,
        bloco: String,
        setting: Option<(String, String)>,
        rodada: Option<&'static str>,
    },
    /// Rejulgamento Promover: a regra sai.
    Tirar {
        candidato: String,
        regra: String,
        rodada: Option<&'static str>,
    },
    /// Rejulgamento Descartar ou SemEfeito: anota a regra.
    Anotar {
        candidato: String,
        regra: String,
        campo: &'static str,
        texto: String,
    },
}

/// O que as decisões viram: mudanças aplicáveis e linhas para o relatório.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plano {
    pub mudancas: Vec<Mudanca>,
    pub linhas: Vec<String>,
}

/// Simulador que decide uma API.
fn sim_da_api(api: &str) -> Simulador {
    Simulador::TODOS
        .into_iter()
        .find(|s| s.apis_decisivas().contains(&api))
        .unwrap_or_default()
}

/// Instruções para as APIs que nenhuma execução declarada cobriu.
fn instrucoes_faltam(cand: &str, c: &Conjunta) -> Vec<String> {
    c.faltam
        .iter()
        .map(|api| {
            let sim = match sim_da_api(api) {
                Simulador::NvtSim => String::new(),
                s => format!(" --sim {}", s.opcao()),
            };
            format!("falta {api}: `nvt-medir auto {cand} --apis {api}{sim}`")
        })
        .collect()
}

/// Instruções para tirar um candidato de "insuficiente".
fn instrucoes(cand: &str, c: &Conjunta) -> Vec<String> {
    let mut v = instrucoes_faltam(cand, c);
    for (_, estrato, e) in &c.efeitos {
        let api = estrato.rsplit('/').next().unwrap_or_default();
        v.extend(relatorio::completar(
            cand,
            &[(estrato.clone(), *e)],
            sim_da_api(api),
        ));
    }
    v
}

/// Ids das execuções, para os textos de rejulgamento.
fn ids(execs: &[Declarada]) -> String {
    execs
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// O que cada decisão conjunta vira (PRD §6.2, §6.4, §6.6). `catalogo` e
/// `jogos`: texto de `regras/settings.toml` e `regras/jogos.toml`; `ganhos`:
/// por candidato promovido.
pub fn planejar(
    conjuntas: &BTreeMap<String, Conjunta>,
    execs: &[Declarada],
    ganhos: &BTreeMap<String, Ganhos>,
    catalogo: &str,
    jogos: &str,
    decisao_id: &str,
) -> Plano {
    let mut p = Plano::default();
    for (nome, c) in conjuntas {
        let efeitos: Vec<String> = c
            .efeitos
            .iter()
            .map(|(x, s, e)| format!("{x}/{s}: {e}"))
            .collect();
        let efeitos = efeitos.join(" · ");
        let cand = candidatos::candidato(nome);
        let rejulga = cand.and_then(|x| x.rejulga);
        if candidatos::eh_composto(nome) {
            p.linhas.push(format!(
                "{nome}: composto, nunca promovido (use decidir --validacao)"
            ));
            continue;
        }
        let so_efeitos: Vec<Efeito> = c.efeitos.iter().map(|(_, _, e)| *e).collect();
        let rodada = relatorio::rodada(c.decisao, &so_efeitos);
        let ev = || {
            let mut g = ganhos.get(nome).cloned().unwrap_or_default();
            g.pela_limitrofe |= rodada.is_some();
            evidencia(execs, &g, Some(decisao_id))
        };
        match (c.decisao, cand) {
            (Decisao::Insuficiente, _) => {
                p.linhas.push(format!("INSUFICIENTE: {nome} — {efeitos}"));
                p.linhas
                    .extend(instrucoes(nome, c).into_iter().map(|l| format!("  {l}")));
            }
            (Decisao::Limitrofe, _) => {
                for (x, s, e) in &c.efeitos {
                    let api = s.rsplit('/').next().unwrap_or_default();
                    p.linhas.extend(relatorio::linhas_limitrofe(
                        nome,
                        &[(format!("{x}/{s}"), *e)],
                        sim_da_api(api),
                    ));
                }
                p.linhas.extend(
                    instrucoes_faltam(nome, c)
                        .into_iter()
                        .map(|l| format!("  {l}")),
                );
            }
            (Decisao::Consultar, _) => p.linhas.push(format!(
                "CONSULTAR: {nome} — melhora junto de piora (noutra API ou métrica): {efeitos}"
            )),
            (Decisao::Descartar, _) => match rejulga {
                Some(r) => {
                    let instavel = c.efeitos.iter().any(|(_, _, e)| *e == Efeito::Instavel);
                    p.mudancas.push(Mudanca::Anotar {
                        candidato: nome.clone(),
                        regra: r.to_owned(),
                        campo: "evidencia",
                        texto: format!(
                            "Rejulgada pelo nvt-medir (decidir {decisao_id}; execuções {}): sem ela {}.",
                            ids(execs),
                            if instavel {
                                "o simulador ficou instável"
                            } else {
                                "piora"
                            }
                        ),
                    });
                }
                None => p.linhas.push(format!("fora: {nome} (piora) — {efeitos}")),
            },
            (Decisao::SemEfeito, _) => {
                // Tendência que a rodada limítrofe não confirmou: conta como
                // sem efeito, e o motivo a cita (PRD §6.2).
                let tendencias: Vec<String> = c
                    .efeitos
                    .iter()
                    .filter(|(_, _, e)| matches!(e, Efeito::Tendencia(_)))
                    .map(|(x, s, e)| format!("{x}/{s}: {e}"))
                    .collect();
                let tendencia = if tendencias.is_empty() {
                    String::new()
                } else {
                    format!(" Tendência sem confirmar ({}).", tendencias.join("; "))
                };
                match rejulga {
                    Some(r) => p.mudancas.push(Mudanca::Anotar {
                        candidato: nome.clone(),
                        regra: r.to_owned(),
                        campo: "motivo",
                        texto: format!(
                            "Sem evidência de ganho no simulador (execuções {}).{tendencia}",
                            ids(execs)
                        ),
                    }),
                    None => p
                        .linhas
                        .push(format!("fora: {nome} (sem ganho medido){tendencia}")),
                }
            }
            (Decisao::Promover, None) => p.linhas.push(format!(
                "PROMOVIDO À MÃO: {nome} — candidato desconhecido; escreva a regra"
            )),
            (Decisao::Promover, Some(x)) => {
                if let Some(r) = x.rejulga {
                    p.mudancas.push(Mudanca::Tirar {
                        candidato: nome.clone(),
                        regra: r.to_owned(),
                        rodada,
                    });
                    continue;
                }
                let ajustes = candidatos::ajustes_windows(nome);
                let sem_catalogo = x.regra.is_none_or(|m| {
                    m.aplicar.iter().any(|(k, _)| {
                        !no_catalogo(catalogo, k) && m.setting.is_none_or(|s| s.nome != *k)
                    })
                });
                if !ajustes.is_empty() && sem_catalogo {
                    // Ajuste do Windows sem `[[sistema]]`: à mão, em E5.
                    if let Some(g) = gatilho_windows(&ajustes, x.energia) {
                        p.linhas.push(format!("CONSULTAR: {nome} — {g}"));
                        continue;
                    }
                    let motivo = candidatos::descricao(nome).unwrap_or_default();
                    for a in &ajustes {
                        p.linhas
                            .push(linha_promover_windows(nome, a, motivo, &ev()));
                    }
                    continue;
                }
                let Some(m) = x.regra else {
                    p.linhas.push(format!(
                        "PROMOVIDO À MÃO: {nome} — sem modelo de regra; escreva a regra"
                    ));
                    continue;
                };
                if let Some(g) = gatilho(m, x.energia, jogos) {
                    p.linhas.push(format!("CONSULTAR: {nome} — {g}"));
                    continue;
                }
                p.mudancas.push(Mudanca::Nova {
                    candidato: nome.clone(),
                    id: m.id.to_owned(),
                    bloco: bloco(m, &ev()),
                    setting: m
                        .setting
                        .filter(|s| !no_catalogo(catalogo, s.nome))
                        .map(|s| (s.nome.to_owned(), bloco_setting(s))),
                    rodada,
                });
            }
        }
    }
    p
}

/// Aplica as mudanças em `raiz/regras/`. O texto resultante passa por
/// `validar` (settings, base) antes de gravar; erro → nada é gravado.
pub fn aplicar_em(
    raiz: &Path,
    mudancas: &[Mudanca],
    validar: fn(&str, &str) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let (p_set, p_base) = (raiz.join(SETTINGS_TOML), raiz.join(BASE_TOML));
    let ler = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let (settings_antes, base_antes) = (ler(&p_set)?, ler(&p_base)?);
    let (mut settings, mut base) = (settings_antes.clone(), base_antes.clone());
    let mut feitas = Vec::new();
    for m in mudancas {
        match m {
            Mudanca::Nova {
                candidato,
                id,
                bloco,
                setting,
                ..
            } => {
                if let Some((nome, b)) = setting {
                    if !no_catalogo(&settings, nome) {
                        settings = com_setting(&settings, b);
                        feitas.push(format!(
                            "[[setting]] `{nome}` acrescentada a {SETTINGS_TOML} ({candidato})"
                        ));
                    }
                }
                if tem_regra(&base, id) {
                    feitas.push(format!("regra `{id}` já está em {BASE_TOML} ({candidato})"));
                } else {
                    base = com_regra(&base, bloco);
                    feitas.push(format!(
                        "regra `{id}` acrescentada a {BASE_TOML} ({candidato})"
                    ));
                }
            }
            Mudanca::Tirar {
                candidato, regra, ..
            } => match sem_regra(&base, regra) {
                Some(x) => {
                    base = x;
                    feitas.push(format!(
                        "regra `{regra}` tirada de {BASE_TOML} ({candidato})"
                    ));
                }
                None => feitas.push(format!("regra `{regra}` não está em {BASE_TOML}")),
            },
            Mudanca::Anotar {
                candidato,
                regra,
                campo,
                texto,
            } => match anotar(&base, regra, campo, texto) {
                Some(x) => {
                    base = x;
                    feitas.push(format!("regra `{regra}`: {campo} anotado ({candidato})"));
                }
                None => feitas.push(format!(
                    "regra `{regra}`: {campo} não anotado (regra ou campo não achado)"
                )),
            },
        }
    }
    validar(&settings, &base)?;
    if settings != settings_antes {
        std::fs::write(&p_set, &settings).map_err(|e| format!("{SETTINGS_TOML}: {e}"))?;
    }
    if base != base_antes {
        std::fs::write(&p_base, &base).map_err(|e| format!("{BASE_TOML}: {e}"))?;
    }
    Ok(feitas)
}

/// `regras/` sem mudanças pendentes no git?
fn regras_limpas() -> bool {
    Command::new("git")
        .args(["status", "--porcelain", "--", "regras"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.is_empty())
}

/// Validação cumulativa (PRD §6.5): ACEITO/RECUSADO/INSUFICIENTE por
/// estrato e por candidato, com as recusadas listadas.
fn texto_validacao(execs: &[Declarada]) -> Result<String, String> {
    let mut t = String::from(
        "══ validação cumulativa (≥ 4 válidas de cada lado; nem piora nem misto) ══\n",
    );
    let mut por_cand: BTreeMap<String, Vec<relatorio::Validacao>> = BTreeMap::new();
    for d in execs {
        let mascara = relatorio::mascara_do_meta(&d.meta);
        for (cenario, api, p) in relatorio::pastas_estratos(&d.pasta) {
            if !d.apis.contains(&api) {
                continue;
            }
            let fora = relatorio::fora_na_api(&mascara, &api);
            let l = relatorio::ler(&p)?;
            let conf = relatorio::ler(&p.join(relatorio::CONFIRMACAO))?;
            let vazio = Vec::new();
            let base = l.grupos.get("base").unwrap_or(&vazio);
            let mut rotulos: BTreeSet<&str> = l.grupos.keys().map(String::as_str).collect();
            rotulos.extend(l.recusadas.iter().map(|r| r.rotulo.as_str()));
            rotulos.remove("base");
            for r in rotulos {
                let cand = l.grupos.get(r).unwrap_or(&vazio);
                let cf = match (conf.grupos.get("base"), conf.grupos.get(r)) {
                    (Some(b), Some(c)) => Some((b.as_slice(), c.as_slice())),
                    _ => None,
                };
                let v = relatorio::validacao_estrato(base, cand, cf, &fora);
                let recusadas: Vec<&relatorio::Recusada> = l
                    .recusadas
                    .iter()
                    .chain(&conf.recusadas)
                    .filter(|x| x.rotulo == r || x.rotulo == "base")
                    .collect();
                let _ = writeln!(
                    t,
                    "{r:<22} {}/{cenario}/{api}: {v} · {} recusadas",
                    d.id,
                    recusadas.len()
                );
                for x in recusadas {
                    let _ = writeln!(t, "{:<22}   {}: {}", "", x.sessao, x.motivo);
                }
                por_cand.entry(r.to_owned()).or_default().push(v);
            }
        }
    }
    t.push('\n');
    for (c, v) in &por_cand {
        let _ = writeln!(t, "{c:<22} → {}", relatorio::validacao(v));
    }
    if por_cand.is_empty() {
        t.push_str("nenhum candidato nas APIs declaradas.\n");
    }
    t.push_str("(nada gravado em regras/)\n");
    Ok(t)
}

/// `nvt-medir decidir <execução>:<apis> [...] [--aplicar] [--validacao]`.
pub fn decidir(args: &[String]) -> Result<(), String> {
    let aplicar = args.iter().any(|a| a == "--aplicar");
    let validacao = args.iter().any(|a| a == "--validacao");
    if aplicar && validacao {
        return Err("--validacao nunca grava em regras/: tire o --aplicar".into());
    }
    if let Some(o) = args
        .iter()
        .find(|a| a.starts_with("--") && *a != "--aplicar" && *a != "--validacao")
    {
        return Err(format!("opção desconhecida {o}"));
    }
    let execs: Vec<Declarada> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(|a| ler_declarada(a))
        .collect::<Result<_, _>>()?;
    validar_declaradas(&execs, validacao)?;
    // Rodada limítrofe sem a descoberta na mesma execução: recusa antes de
    // gravar qualquer coisa (PRD §6.4).
    for d in &execs {
        relatorio::conferir_rodadas(&d.pasta).map_err(|e| format!("{}: {e}", d.id))?;
    }
    let id = auto::carimbo();
    let pasta = Path::new(crate::PASTA).join("decisoes").join(&id);
    std::fs::create_dir_all(&pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    let entrada = json!({
        "execucoes": execs.iter().map(|d| json!({
            "id": d.id,
            "apis": d.apis,
            "simulador": d.sim().nome(),
            "cena": d.texto("cena"),
        })).collect::<Vec<_>>(),
        "aplicar": aplicar,
        "validacao": validacao,
    });
    let gravar = |nome: &str, conteudo: &str| {
        std::fs::write(pasta.join(nome), conteudo).map_err(|e| format!("{nome}: {e}"))
    };
    gravar(
        "entrada.json",
        &serde_json::to_string_pretty(&entrada).unwrap_or_default(),
    )?;
    let cabecalho = format!(
        "decidir {id}: {}\n\n",
        execs
            .iter()
            .map(|d| format!("{} ({}: {})", d.id, d.sim().nome(), d.apis.join(", ")))
            .collect::<Vec<_>>()
            .join(" + ")
    );
    if validacao {
        let t = cabecalho + &texto_validacao(&execs)?;
        gravar("decisao.txt", &t)?;
        println!("{t}");
        return Ok(());
    }

    let (entradas, avaliacoes) = ler_execucoes(&execs)?;
    let conjuntas = juntar(&entradas);
    let sem_piora = vereditos_sem_piora(&execs, &conjuntas)?;
    let mut ganhos_por: BTreeMap<String, Ganhos> = BTreeMap::new();
    for (c, j) in &conjuntas {
        if j.decisao == Decisao::Promover {
            let mut g = Ganhos {
                pela_limitrofe: relatorio::rodada(j.decisao, &so_efeitos(j)).is_some(),
                ..Ganhos::default()
            };
            for (d, av) in execs.iter().zip(&avaliacoes) {
                g.normais.extend(ganhos(d, c)?);
                if g.pela_limitrofe {
                    g.limitrofe.extend(ganhos_limitrofe(d, av, c)?);
                }
            }
            ganhos_por.insert(c.clone(), g);
        }
    }
    let ler = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let (catalogo, jogos) = (ler(SETTINGS_TOML)?, ler(JOGOS_TOML)?);
    let plano = planejar(&conjuntas, &execs, &ganhos_por, &catalogo, &jogos, &id);

    let mut t = cabecalho;
    t.push_str(&texto_decisoes(&conjuntas, &sem_piora));
    t.push('\n');
    t.push_str(&relatorio::texto_tendencias(&tendencias_declaradas(
        &execs,
        &avaliacoes,
    )));
    t.push_str("\n══ saídas que nunca são aplicadas ══\n");
    if plano.linhas.is_empty() {
        t.push_str("nenhuma.\n");
    }
    for l in &plano.linhas {
        let _ = writeln!(t, "{l}");
    }
    let mut proposta = format!("# Proposta do nvt-medir decidir {id}.\n");
    t.push_str("\n══ aplicável (Promover e rejulgamentos) ══\n");
    if plano.mudancas.is_empty() {
        t.push_str("nada.\n");
    }
    for m in &plano.mudancas {
        match m {
            Mudanca::Nova {
                candidato,
                id: r,
                bloco,
                setting,
                rodada,
            } => {
                let _ = writeln!(t, "{candidato}: regra nova `{r}`{}", pela(*rodada));
                if let Some((_, b)) = setting {
                    proposta.push('\n');
                    proposta.push_str(b);
                }
                proposta.push_str(&marca(*rodada));
                proposta.push('\n');
                proposta.push_str(bloco);
            }
            Mudanca::Tirar {
                candidato,
                regra,
                rodada,
            } => {
                let _ = writeln!(t, "{candidato}: tirar a regra `{regra}`{}", pela(*rodada));
                let _ = writeln!(
                    proposta,
                    "{}\n# tirar a regra `{regra}` ({candidato})",
                    marca(*rodada)
                );
            }
            Mudanca::Anotar {
                candidato,
                regra,
                campo,
                texto,
            } => {
                let _ = writeln!(t, "{candidato}: anotar `{regra}`.{campo}: {texto}");
                let _ = writeln!(proposta, "\n# `{regra}`.{campo} += {texto}");
            }
        }
    }
    gravar("promocao.toml", &proposta)?;

    if aplicar && !plano.mudancas.is_empty() {
        if !regras_limpas() {
            return Err(
                "regras/ tem mudanças pendentes no git: nada aplicado (veja promocao.toml)".into(),
            );
        }
        if let Some(agora) = crate::ambiente::regras_atuais()? {
            let agora = (
                agora.get("sha_settings").and_then(Value::as_str),
                agora.get("sha_base").and_then(Value::as_str),
            );
            if execs
                .iter()
                .any(|d| auto::sha_regras(&d.meta).map(|(s, b)| (Some(s), Some(b))) != Some(agora))
            {
                return Err(
                    "as regras da árvore mudaram depois destas execuções: meça de novo; nada aplicado"
                        .into(),
                );
            }
        }
        let feitas = aplicar_em(
            Path::new("."),
            &plano.mudancas,
            crate::ambiente::validar_regras,
        )?;
        t.push_str("\n══ aplicado ══\n");
        for f in feitas {
            let _ = writeln!(t, "{f}");
        }
        t.push_str("rode `cargo test --workspace` e confira o `git diff regras/`.\n");
    } else if !plano.mudancas.is_empty() {
        t.push_str("(sem --aplicar: nada gravado em regras/)\n");
    }
    gravar("decisao.txt", &t)?;

    // Decisões conjuntas: o `auto` padrão pula os decididos.
    let cenas: Vec<String> = execs.iter().map(|d| d.texto("cena").to_owned()).collect();
    let mut conj = auto::ler_decisoes(auto::DECISOES_CONJUNTAS);
    for (c, j) in &conjuntas {
        let decidido = Decidido::novo(
            j.decisao,
            &so_efeitos(j),
            format!("decidir {id}"),
            String::new(),
            cenas.clone(),
        );
        conj.insert(
            c.clone(),
            match sem_piora.get(c) {
                Some(v) => decidido.com_sem_piora(v.clone()),
                None => decidido,
            },
        );
    }
    auto::gravar_decisoes(auto::DECISOES_CONJUNTAS, &conj)?;
    println!("{t}");
    Ok(())
}

/// Efeitos de uma decisão conjunta, sem a execução e o estrato.
fn so_efeitos(j: &Conjunta) -> Vec<Efeito> {
    j.efeitos.iter().map(|(_, _, e)| *e).collect()
}

/// ` (entrou pela rodada limítrofe)` de uma mudança.
fn pela(rodada: Option<&str>) -> &'static str {
    if rodada.is_some() {
        " (entrou pela rodada limítrofe)"
    } else {
        ""
    }
}

/// Comentário `# rodada = "limitrofe"` da proposta.
fn marca(rodada: Option<&str>) -> String {
    rodada
        .map(|r| format!("\n# rodada = \"{r}\" ({})", relatorio::criterio_limitrofe()))
        .unwrap_or_default()
}

/// Efeitos (para [`juntar`]) e avaliações das execuções declaradas.
pub type Lidas = (Vec<(Declarada, Efeitos)>, Vec<relatorio::Avaliacao>);

/// Efeitos e avaliações das execuções declaradas. A rodada limítrofe de cada
/// estrato vem das subpastas da mesma execução ([`relatorio::avaliar`]);
/// rodada sem a descoberta na mesma execução é recusada
/// ([`relatorio::conferir_rodadas`], PRD §6.4).
pub fn ler_execucoes(execs: &[Declarada]) -> Result<Lidas, String> {
    let mut entradas = Vec::new();
    let mut avaliacoes = Vec::new();
    for d in execs {
        relatorio::conferir_rodadas(&d.pasta).map_err(|e| format!("{}: {e}", d.id))?;
        let av = relatorio::avaliar(&d.pasta)?;
        entradas.push((d.clone(), av.efeitos.clone()));
        avaliacoes.push(av);
    }
    Ok((entradas, avaliacoes))
}

/// Tendências das APIs declaradas, com a execução na frente do estrato.
fn tendencias_declaradas(
    execs: &[Declarada],
    avaliacoes: &[relatorio::Avaliacao],
) -> Vec<relatorio::LinhaTendencia> {
    execs
        .iter()
        .zip(avaliacoes)
        .flat_map(|(d, av)| {
            av.tendencias
                .iter()
                .filter(|l| {
                    l.estrato
                        .rsplit('/')
                        .next()
                        .is_some_and(|api| d.apis.iter().any(|a| a == api))
                })
                .map(|l| relatorio::LinhaTendencia {
                    estrato: format!("{}/{}", d.id, l.estrato),
                    ..l.clone()
                })
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use relatorio::Grupo;

    const BASE: &str = "\
versao_schema = 1

# ── Baseline ──

[[regra]]
id = \"a\"
descricao = \"A\"
motivo = \"Motivo A.\"

[regra.aplicar]
x = \"on\"

[[regra]]
id = \"b\"
descricao = \"B\"

# ── Outra seção ──

[[regra]]
id = \"c\"
";

    const SETTINGS_REAL: &str = include_str!("../../../regras/settings.toml");
    const BASE_REAL: &str = include_str!("../../../regras/base.toml");
    const JOGOS_REAL: &str = include_str!("../../../regras/jogos.toml");

    #[test]
    fn tira_so_o_bloco_da_regra() {
        let t = sem_regra(BASE, "a").unwrap();
        assert!(!t.contains("id = \"a\""));
        assert!(!t.contains("x = \"on\""));
        assert!(t.contains("id = \"b\""));
        assert!(t.contains("# ── Baseline ──\n\n[[regra]]\nid = \"b\""));
        let t = sem_regra(BASE, "b").unwrap();
        assert!(t.contains("x = \"on\"\n\n# ── Outra seção ──"));
        assert!(t.contains("id = \"c\""));
        let t = sem_regra(BASE, "c").unwrap();
        assert!(t.ends_with("# ── Outra seção ──\n"));
        assert!(sem_regra(BASE, "z").is_none());
    }

    #[test]
    fn anota_o_campo_da_regra() {
        let t = anotar(BASE, "a", "motivo", "Sem \"ganho\".").unwrap();
        assert!(t.contains("motivo = \"Motivo A. Sem \\\"ganho\\\".\""));
        let v: toml::Value = toml::from_str(&t).unwrap();
        assert_eq!(
            v["regra"][0]["motivo"].as_str(),
            Some("Motivo A. Sem \"ganho\".")
        );
        // Não repete.
        assert_eq!(anotar(&t, "a", "motivo", "Sem \"ganho\".").unwrap(), t);
        assert!(anotar(BASE, "b", "motivo", "x").is_none());
        assert!(anotar(BASE, "z", "motivo", "x").is_none());
    }

    #[test]
    fn bloco_vira_toml_valido() {
        let m = candidatos::candidato("prioridade-alta-jogo")
            .and_then(|c| c.regra)
            .unwrap();
        let b = bloco(m, "medido \"assim\"");
        let t = com_regra(BASE, &b);
        let v: toml::Value = toml::from_str(&t).unwrap();
        let regras = v["regra"].as_array().unwrap();
        let r = regras.last().unwrap();
        assert_eq!(r["id"].as_str(), Some("windows-prioridade-alta-por-jogo"));
        assert_eq!(r["evidencia"].as_str(), Some("medido \"assim\""));
        assert_eq!(r["quando"]["jogo_competitivo"].as_bool(), Some(true));
        assert_eq!(r["aplicar"]["prioridade_cpu"].as_str(), Some("alta"));
    }

    #[test]
    fn delta_com_virgula() {
        assert_eq!(formatar_delta(-12.345), "-12,3%");
        assert_eq!(formatar_delta(3.0), "+3,0%");
    }

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nvt-medir-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn arquivos(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn auto_nao_aplica() {
        let raiz = pasta_de_teste("auto-nao-aplica");
        std::fs::create_dir_all(raiz.join("regras")).unwrap();
        std::fs::write(raiz.join("regras/base.toml"), BASE_REAL).unwrap();
        let exec = raiz.join("20261206-010203");
        std::fs::create_dir_all(&exec).unwrap();
        std::fs::write(
            exec.join("meta.json"),
            r#"{"simulador":"nvt-bevy","apis":["dx12","vulkan"],"cena":"x"}"#,
        )
        .unwrap();
        let real = || {
            std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../regras/base.toml"
            ))
            .unwrap()
        };
        let antes = real();
        let mut d = BTreeMap::new();
        d.insert("prioridade-alta-jogo".to_owned(), Decisao::Promover);
        d.insert("sem-sync".to_owned(), Decisao::Promover);
        let t = gerar(&exec, &d).unwrap();
        let proposta = std::fs::read_to_string(exec.join("promocao.toml")).unwrap();
        let tmp_base = std::fs::read_to_string(raiz.join("regras/base.toml")).unwrap();
        let em_exec = arquivos(&exec);
        let em_raiz = arquivos(&raiz);
        let _ = std::fs::remove_dir_all(&raiz);
        assert_eq!(em_exec, ["meta.json", "promocao.toml"]);
        assert_eq!(em_raiz, ["20261206-010203", "regras"]);
        assert_eq!(tmp_base, BASE_REAL);
        assert_eq!(real(), antes);
        assert!(proposta.contains("windows-prioridade-alta-por-jogo"));
        assert!(proposta.contains("tirar a regra `sync-desligado`"));
        assert!(proposta.contains("decidir 20261206-010203:dx12,vulkan"));
        assert!(t.contains("nada gravado em regras/"));
    }

    fn meta_bevy() -> Value {
        json!({
            "simulador": "nvt-bevy",
            "cena": crate::sim::CENA_BEVY,
            "apis": ["dx12", "vulkan"],
            "gpu": "NVIDIA GeForce RTX 2060 SUPER",
            "driver": "621.40",
            "uteis": 12,
            "capacidades": {"vrr": true},
            "tela": {"hz": 240},
            "regras": {"sha_settings": "aaaaaaaaaaaaaaaa", "sha_base": "bbbbbbbbbbbbbbbb"},
            "candidatos": ["sem-sync"],
        })
    }

    fn meta_sim() -> Value {
        let mut m = meta_bevy();
        m["simulador"] = json!("nvt-sim");
        m["cena"] = json!(auto::CENA);
        m["apis"] = json!(["dx11", "dx12", "vulkan"]);
        m
    }

    fn decl(id: &str, meta: Value, apis: &[&str]) -> Declarada {
        Declarada {
            id: id.into(),
            pasta: PathBuf::from(id),
            meta,
            apis: apis.iter().map(|a| a.to_string()).collect(),
        }
    }

    #[test]
    fn evidencia_cita_cada_execucao() {
        let execs = [
            decl("20261206-010203", meta_bevy(), &["dx12", "vulkan"]),
            decl("20261206-013000", meta_sim(), &["dx11"]),
        ];
        let t = evidencia(
            &execs,
            &Ganhos {
                normais: vec!["x/livre/dx12: FPS médio +3,0%".into()],
                ..Ganhos::default()
            },
            Some("d1"),
        );
        // Caminho normal: sem a rodada limítrofe.
        assert!(!t.contains("rodada limítrofe"), "{t}");
        for s in [
            "20261206-010203",
            "20261206-013000",
            "nvt-bevy",
            "nvt-sim,",
            "APIs dx12 e vulkan",
            "APIs dx11",
            "NVIDIA GeForce RTX 2060 SUPER",
            "driver 621.40",
            crate::sim::CENA_BEVY,
            auto::CENA,
            "240 Hz",
            "regras base bbbbbbbbbbbb settings aaaaaaaaaaaa",
            "decidir d1",
            "2 execuções",
            "FPS médio +3,0%",
        ] {
            assert!(t.contains(s), "falta “{s}” em: {t}");
        }
    }

    #[test]
    fn decidir_recusa() {
        let bevy = || decl("b", meta_bevy(), &["dx12", "vulkan"]);
        let sim = || decl("s", meta_sim(), &["dx11"]);
        assert_eq!(validar_declaradas(&[bevy(), sim()], false), Ok(()));
        assert!(validar_declaradas(&[], false).is_err());
        // API repetida.
        let s2 = decl("s2", meta_sim(), &["dx11"]);
        assert!(validar_declaradas(&[sim(), s2], false).is_err());
        // nvt-sim:dx12 não é decisiva.
        assert!(validar_declaradas(&[decl("s", meta_sim(), &["dx12"])], false).is_err());
        // API que a execução não mediu.
        let mut so12 = meta_bevy();
        so12["apis"] = json!(["dx12"]);
        assert!(validar_declaradas(&[decl("b", so12, &["vulkan"])], false).is_err());
        // GPU, driver, Hz, capacidades e sha diferentes.
        for (k, v) in [
            ("/gpu", json!("outra")),
            ("/driver", json!("600.00")),
            ("/tela", json!({"hz": 144})),
            ("/capacidades", json!({"vrr": false})),
            (
                "/regras",
                json!({"sha_settings": "aaaaaaaaaaaaaaaa", "sha_base": "c"}),
            ),
            ("/regras", Value::Null),
        ] {
            let mut m = meta_sim();
            *m.pointer_mut(k).unwrap() = v;
            assert!(
                validar_declaradas(&[bevy(), decl("s", m, &["dx11"])], false).is_err(),
                "{k}"
            );
        }
        // Sem as regras aplicadas (execução anterior ao ambiente do
        // repositório), mesmo sozinha.
        let mut sem_regras = meta_sim();
        sem_regras["regras"] = Value::Null;
        assert!(validar_declaradas(&[decl("s", sem_regras, &["dx11"])], false).is_err());
        // Cena antiga.
        let mut antiga = meta_sim();
        antiga["cena"] = json!("nvt-sim 2");
        assert!(validar_declaradas(&[decl("s", antiga, &["dx11"])], false).is_err());
        // Cena do Bevy com outra latência (configuração da fase B1).
        let mut b1 = meta_bevy();
        b1["cena"] = json!(Simulador::Bevy.cena_com(1, false));
        assert!(validar_declaradas(&[decl("b", b1, &["dx12"])], false).is_err());
        // Com --base-de.
        let mut base_de = meta_sim();
        base_de["base_de"] = json!("3eb74b8");
        assert!(validar_declaradas(&[decl("s", base_de.clone(), &["dx11"])], false).is_err());
        assert_eq!(
            validar_declaradas(&[decl("s", base_de, &["dx11"])], true),
            Ok(())
        );
        // Só compostos.
        let mut comp = meta_sim();
        comp["candidatos"] = json!(["ciclo-final", "ciclo-final-jogo"]);
        assert!(validar_declaradas(&[decl("s", comp.clone(), &["dx11"])], false).is_err());
        assert_eq!(
            validar_declaradas(&[decl("s", comp, &["dx11"])], true),
            Ok(())
        );
    }

    fn efeitos(v: &[(&str, &str, Efeito)]) -> Efeitos {
        let mut m: Efeitos = BTreeMap::new();
        for (c, s, e) in v {
            m.entry((*c).to_owned())
                .or_default()
                .push(((*s).to_owned(), *e));
        }
        m
    }

    #[test]
    fn decidir_junta_execucoes() {
        let g = Grupo::Estabilidade;
        let sim = decl("s", meta_sim(), &["dx11"]);
        let bevy = decl("b", meta_bevy(), &["dx12", "vulkan"]);
        let e_sim = efeitos(&[
            ("sem-sync", "livre/dx11", Efeito::Piora(g)),
            (
                "sem-filtragem-alto-desempenho",
                "livre/dx11",
                Efeito::Neutro,
            ),
            // DX12 do nvt-sim não foi declarada: não conta.
            (
                "sem-filtragem-alto-desempenho",
                "livre/dx12",
                Efeito::Piora(g),
            ),
        ]);
        let e_bevy = efeitos(&[
            ("sem-sync", "livre/dx12", Efeito::Neutro),
            ("sem-sync", "livre/vulkan", Efeito::Melhora(g)),
            (
                "sem-filtragem-alto-desempenho",
                "livre/dx12",
                Efeito::Melhora(g),
            ),
            (
                "sem-filtragem-alto-desempenho",
                "livre/vulkan",
                Efeito::Neutro,
            ),
            ("sem-baixa-latencia", "livre/dx12", Efeito::Neutro),
            ("sem-baixa-latencia", "livre/vulkan", Efeito::Neutro),
        ]);
        let j = juntar(&[(sim, e_sim), (bevy, e_bevy)]);
        assert_eq!(j["sem-sync"].decisao, Decisao::Consultar);
        let f = &j["sem-filtragem-alto-desempenho"];
        assert_eq!(f.decisao, Decisao::Promover);
        assert_eq!(f.efeitos.len(), 3);
        let l = &j["sem-baixa-latencia"];
        assert_eq!(l.decisao, Decisao::Insuficiente);
        assert_eq!(l.faltam, ["dx11"]);
        let i = instrucoes("sem-baixa-latencia", l);
        assert_eq!(
            i,
            ["falta dx11: `nvt-medir auto sem-baixa-latencia --apis dx11`"]
        );
    }

    const MODELO_GLOBAL_ENERGIA: ModeloRegra = ModeloRegra {
        id: "x-energia-global",
        descricao: "x",
        escopo: "global",
        impacto_visual: "nenhum",
        motivo: "x",
        quando: &[],
        aplicar: &[("energia", "desempenho_maximo")],
        setting: None,
    };

    #[test]
    fn gatilhos_de_consulta() {
        let sem_genericos =
            "versao_schema = 3\n[[jogo]]\nid = \"cs2\"\nexecutaveis = [\"cs2.exe\"]\n";
        // Energia ou clock em regra global: consulta; por jogo, não.
        assert!(gatilho(&MODELO_GLOBAL_ENERGIA, false, sem_genericos).is_some());
        let por_jogo = ModeloRegra {
            escopo: "por_jogo",
            ..MODELO_GLOBAL_ENERGIA
        };
        assert!(gatilho(&por_jogo, false, sem_genericos).is_none());
        // Marcada como energia/clock pela varredura.
        let outro = ModeloRegra {
            aplicar: &[("shader_cache", "on")],
            ..MODELO_GLOBAL_ENERGIA
        };
        assert!(gatilho(&outro, false, sem_genericos).is_none());
        assert!(gatilho(&outro, true, sem_genericos).is_some());
        let boost = candidatos::candidato("platform-boost-jogo").unwrap();
        assert!(gatilho(boost.regra.unwrap(), boost.energia, JOGOS_REAL).is_none());
        // IFEO com exe genérico na base.
        let prio = candidatos::candidato("prioridade-alta-jogo")
            .and_then(|c| c.regra)
            .unwrap();
        assert!(gatilho(prio, false, JOGOS_REAL).is_some());
        assert!(gatilho(prio, false, sem_genericos).is_none());
        // Windows W5: energia global consulta; por exe, não.
        let global = candidatos::ajustes_windows("game-mode-off");
        assert!(gatilho_windows(&global, true).is_some());
        assert!(gatilho_windows(&global, false).is_none());
        let por_exe = candidatos::ajustes_windows("prioridade-alta-jogo");
        assert!(gatilho_windows(&por_exe, true).is_none());
        // Chave fora de CHAVES_PERMITIDAS não é consulta (D7): vira
        // PROMOVER-WINDOWS.
        let p = planejar(
            &conjunta("game-mode-off", Decisao::Promover),
            &[decl("b", meta_bevy(), &["dx12", "vulkan"])],
            &BTreeMap::new(),
            SETTINGS_REAL,
            JOGOS_REAL,
            "d",
        );
        assert!(
            p.linhas.iter().all(|l| !l.starts_with("CONSULTAR")),
            "{p:?}"
        );
        assert!(p.linhas.iter().any(|l| l.starts_with("PROMOVER-WINDOWS")));
    }

    fn conjunta(c: &str, d: Decisao) -> BTreeMap<String, Conjunta> {
        let mut m = BTreeMap::new();
        m.insert(
            c.to_owned(),
            Conjunta {
                decisao: d,
                efeitos: vec![("b".into(), "livre/dx12".into(), Efeito::Neutro)],
                faltam: Vec::new(),
            },
        );
        m
    }

    fn raiz_com_regras(nome: &str) -> PathBuf {
        let raiz = pasta_de_teste(nome);
        std::fs::create_dir_all(raiz.join("regras")).unwrap();
        std::fs::write(raiz.join(SETTINGS_TOML), SETTINGS_REAL).unwrap();
        std::fs::write(raiz.join(BASE_TOML), BASE_REAL).unwrap();
        raiz
    }

    #[test]
    fn promover_windows() {
        let execs = [decl("b", meta_bevy(), &["dx12", "vulkan"])];
        let p = planejar(
            &conjunta("game-mode-off", Decisao::Promover),
            &execs,
            &BTreeMap::new(),
            SETTINGS_REAL,
            JOGOS_REAL,
            "d",
        );
        assert!(p.mudancas.is_empty());
        let l = &p.linhas[0];
        assert!(
            l.starts_with(
                "PROMOVER-WINDOWS: HKCU\\Software\\Microsoft\\GameBar\\AutoGameModeEnabled = 0 (global)"
            ),
            "{l}"
        );
        assert!(l.contains("evidencia = \"nvt-medir decidir d"));
        assert!(l.contains("motivo = "));
        // --aplicar não grava nada dele.
        let raiz = raiz_com_regras("promover-windows");
        let feitas = aplicar_em(&raiz, &p.mudancas, crate::ambiente::validar_regras).unwrap();
        let s = std::fs::read_to_string(raiz.join(SETTINGS_TOML)).unwrap();
        let b = std::fs::read_to_string(raiz.join(BASE_TOML)).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert!(feitas.is_empty());
        assert_eq!((s.as_str(), b.as_str()), (SETTINGS_REAL, BASE_REAL));
        // `[[sistema]]` já no catálogo (prioridade_cpu): caminho normal, com
        // o gatilho do IFEO enquanto houver exe genérico.
        let prio = conjunta("prioridade-alta-jogo", Decisao::Promover);
        let p = planejar(
            &prio,
            &execs,
            &BTreeMap::new(),
            SETTINGS_REAL,
            JOGOS_REAL,
            "d",
        );
        assert!(p.mudancas.is_empty());
        assert!(p.linhas[0].starts_with("CONSULTAR: prioridade-alta-jogo"));
        let sem_genericos = "versao_schema = 3\n";
        let p = planejar(
            &prio,
            &execs,
            &BTreeMap::new(),
            SETTINGS_REAL,
            sem_genericos,
            "d",
        );
        assert!(
            matches!(&p.mudancas[..], [Mudanca::Nova { id, .. }] if id == "windows-prioridade-alta-por-jogo")
        );
        assert!(p.linhas.is_empty());
    }

    #[test]
    fn evidencia_limitrofe() {
        let execs = [decl("b", meta_bevy(), &["dx12", "vulkan"])];
        let conj = |nome: &str, e: Efeito| {
            let mut m = BTreeMap::new();
            m.insert(
                nome.to_owned(),
                Conjunta {
                    decisao: Decisao::Promover,
                    efeitos: vec![
                        ("b".into(), "jogo/dx12".into(), e),
                        ("b".into(), "jogo/vulkan".into(), Efeito::Neutro),
                    ],
                    faltam: Vec::new(),
                },
            );
            m
        };
        let nome = "platform-boost-jogo";
        let linha = "b/jogo/dx12: rodada FPS médio +1,4% (p ≈ 1/12870); confirmação FPS médio +1,3% (p ≈ 1/12870)";
        let mut ganhos = BTreeMap::new();
        ganhos.insert(
            nome.to_owned(),
            Ganhos {
                limitrofe: vec![linha.into()],
                ..Ganhos::default()
            },
        );
        let planejar_com = |c: &BTreeMap<String, Conjunta>, g: &BTreeMap<String, Ganhos>| {
            planejar(c, &execs, g, SETTINGS_REAL, JOGOS_REAL, "d")
        };
        let p = planejar_com(&conj(nome, Efeito::MelhoraLimitrofe(Grupo::Fps)), &ganhos);
        let [Mudanca::Nova { bloco, rodada, .. }] = &p.mudancas[..] else {
            panic!("{p:?}");
        };
        assert_eq!(*rodada, Some("limitrofe"));
        assert!(
            bloco.contains(
                "Entrou pela rodada limítrofe (8×8, ganho ≥ 1 %, p ≤ 1/70; confirmação 8×8, p ≤ 1/20)"
            ),
            "{bloco}"
        );
        assert!(bloco.contains(linha), "{bloco}");
        assert!(
            bloco.contains("decidir d, 1 execução: b (nvt-bevy"),
            "{bloco}"
        );
        // Promover pelo caminho normal: sem o texto nem a rodada.
        let p = planejar_com(&conj(nome, Efeito::Melhora(Grupo::Fps)), &BTreeMap::new());
        let [Mudanca::Nova { bloco, rodada, .. }] = &p.mudancas[..] else {
            panic!("{p:?}");
        };
        assert_eq!(*rodada, None);
        assert!(!bloco.contains("rodada limítrofe"), "{bloco}");
        // Rejulgamento: a regra sai, marcada.
        let p = planejar_com(
            &conj("sem-sync", Efeito::MelhoraLimitrofe(Grupo::Estabilidade)),
            &BTreeMap::new(),
        );
        assert!(
            matches!(
                &p.mudancas[..],
                [Mudanca::Tirar {
                    rodada: Some("limitrofe"),
                    ..
                }]
            ),
            "{p:?}"
        );
        // Tendência num rejulgamento: sem efeito, e o motivo a cita (§6.2).
        let mut t = conj("sem-sync", Efeito::Tendencia(Grupo::Estabilidade));
        t.get_mut("sem-sync").unwrap().decisao = Decisao::SemEfeito;
        let p = planejar_com(&t, &BTreeMap::new());
        assert!(
            matches!(&p.mudancas[..], [Mudanca::Anotar { campo: "motivo", texto, .. }] if texto.contains("Tendência sem confirmar")),
            "{p:?}"
        );
        // decisoes*.json: `rodada = "limitrofe"` só no Promover por ela.
        let json = |e: Efeito| {
            serde_json::to_value(Decidido::novo(
                Decisao::Promover,
                &[e, Efeito::Neutro],
                "x".into(),
                "c".into(),
                Vec::new(),
            ))
            .unwrap()
        };
        let v = json(Efeito::MelhoraLimitrofe(Grupo::Fps));
        assert_eq!(v["rodada"], "limitrofe");
        let lido: Decidido = serde_json::from_value(v).unwrap();
        assert_eq!(lido.rodada.as_deref(), Some("limitrofe"));
        assert!(json(Efeito::Melhora(Grupo::Fps)).get("rodada").is_none());
    }

    #[test]
    fn decidir_le_rodada_limitrofe() {
        use relatorio::{LIMITROFE, LIMITROFE_CONFIRMACAO, gravar_fts};
        let raiz = pasta_de_teste("decidir-rodada");
        let exec = |id: &str| {
            let p = raiz.join(id);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("meta.json"), meta_bevy().to_string()).unwrap();
            Declarada {
                id: id.into(),
                pasta: p,
                meta: meta_bevy(),
                apis: Vec::new(),
            }
        };
        // e1: descoberta com +1,5 % (dispara); rodada e confirmação 8×8 com
        // +1,5 % e faixas separadas.
        let d1 = Declarada {
            apis: vec!["dx12".into()],
            ..exec("e1")
        };
        let p = d1.pasta.join("livre/dx12");
        gravar_fts(&p, "base", 4096, 4);
        gravar_fts(&p, "x", 4035, 4);
        for sub in [LIMITROFE, LIMITROFE_CONFIRMACAO] {
            gravar_fts(&p.join(sub), "base", 4096, 8);
            gravar_fts(&p.join(sub), "x", 4035, 8);
        }
        let (entradas, avs) = ler_execucoes(std::slice::from_ref(&d1)).unwrap();
        let g = ganhos_limitrofe(&d1, &avs[0], "x").unwrap();
        // e3: só a descoberta de `x`; e2: a rodada de `x` sem a descoberta.
        let d3 = Declarada {
            apis: vec!["dx12".into()],
            ..exec("e3")
        };
        gravar_fts(&d3.pasta.join("livre/dx12"), "base", 4096, 4);
        gravar_fts(&d3.pasta.join("livre/dx12"), "x", 4035, 4);
        let d2 = Declarada {
            apis: vec!["vulkan".into()],
            ..exec("e2")
        };
        let q = d2.pasta.join("livre/dx12");
        gravar_fts(&q, "base", 4096, 4);
        gravar_fts(&q.join(LIMITROFE), "base", 4096, 8);
        gravar_fts(&q.join(LIMITROFE), "x", 4035, 8);
        gravar_fts(&d2.pasta.join("livre/vulkan"), "base", 4096, 4);
        let recusa = ler_execucoes(&[d3.clone(), d2]);
        let (so_descoberta, _) = ler_execucoes(&[d3]).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);

        assert_eq!(
            entradas[0].1["x"],
            [(
                "livre/dx12".to_owned(),
                Efeito::MelhoraLimitrofe(Grupo::Estabilidade)
            )]
        );
        assert_eq!(juntar(&entradas)["x"].decisao, Decisao::Promover);
        assert_eq!(g.len(), 1, "{g:?}");
        assert!(
            g[0].starts_with("e1/livre/dx12: rodada frametime p99 -1,"),
            "{g:?}"
        );
        assert!(g[0].contains("; confirmação frametime p99 -1,"), "{g:?}");
        assert!(g[0].contains("(p ≈ 1/12870)"), "{g:?}");
        // Descoberta numa execução e rodada noutra: recusa.
        let erro = recusa.unwrap_err();
        assert!(erro.starts_with("e2: livre/dx12/limitrofe"), "{erro}");
        // Rodada não concluída: LIMÍTROFE, e o --aplicar não grava nada.
        let j = juntar(&so_descoberta);
        assert_eq!(
            j["x"].efeitos,
            [(
                "e3".to_owned(),
                "livre/dx12".to_owned(),
                Efeito::Limitrofe(Grupo::Estabilidade)
            )]
        );
        assert_eq!(j["x"].decisao, Decisao::Limitrofe);
        let p = planejar(&j, &[], &BTreeMap::new(), SETTINGS_REAL, JOGOS_REAL, "d");
        assert!(p.mudancas.is_empty());
        assert_eq!(
            p.linhas,
            [
                "LIMÍTROFE: x — rodada extra não concluída em e3/livre/dx12; refazer `nvt-medir auto x --apis dx12 --sim bevy`"
            ]
        );
        let r = raiz_com_regras("decidir-rodada-aplicar");
        let feitas = aplicar_em(&r, &p.mudancas, crate::ambiente::validar_regras).unwrap();
        let s = std::fs::read_to_string(r.join(SETTINGS_TOML)).unwrap();
        let b = std::fs::read_to_string(r.join(BASE_TOML)).unwrap();
        let _ = std::fs::remove_dir_all(&r);
        assert!(feitas.is_empty());
        assert_eq!((s.as_str(), b.as_str()), (SETTINGS_REAL, BASE_REAL));
    }

    #[test]
    fn decidir_diz_se_houve_piora_sem_mudar_a_decisao() {
        use relatorio::gravar_fts;
        let raiz = pasta_de_teste("decidir-sem-piora");
        let pasta = raiz.join("e1");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("meta.json"), meta_bevy().to_string()).unwrap();
        let d = Declarada {
            id: "e1".into(),
            pasta: pasta.clone(),
            meta: meta_bevy(),
            apis: vec!["dx12".into()],
        };
        let dx12 = pasta.join("livre/dx12");
        gravar_fts(&dx12, "base", 4096, 4);
        // 5 % mais lento, igual à base, 5 % mais rápido e só 3 sessões.
        gravar_fts(&dx12, "pior", 4300, 4);
        gravar_fts(&dx12, "igual", 4096, 4);
        gravar_fts(&dx12, "melhor", 3900, 4);
        gravar_fts(&dx12, "curto", 4300, 3);
        let (entradas, _) = ler_execucoes(std::slice::from_ref(&d)).unwrap();
        let conj = juntar(&entradas);
        let v = vereditos_sem_piora(std::slice::from_ref(&d), &conj).unwrap();
        // Uma API que ninguém mediu fica como lacuna.
        let mut faltando = conj["igual"].clone();
        faltando.faltam = vec!["dx11".into()];
        let faltando = BTreeMap::from([("igual".to_owned(), faltando)]);
        let v_faltando = vereditos_sem_piora(std::slice::from_ref(&d), &faltando).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);

        // A decisão é a de sempre.
        assert_eq!(conj["pior"].decisao, Decisao::Descartar);
        assert_eq!(conj["igual"].decisao, Decisao::SemEfeito);
        assert_eq!(conj["melhor"].decisao, Decisao::Insuficiente);
        assert_eq!(conj["curto"].decisao, Decisao::Insuficiente);
        // O veredito: a métrica e a API que pioraram, sem confirmação pedida.
        let SemPiora::Nao(pioras) = &v["pior"] else {
            panic!("{:?}", v["pior"]);
        };
        assert_eq!(pioras.len(), 1, "{pioras:?}");
        assert!(
            pioras[0].starts_with("e1/livre/dx12: frametime p99 +4.")
                && pioras[0].contains("1% low -"),
            "{pioras:?}"
        );
        assert_eq!(v["igual"], SemPiora::Sim);
        assert_eq!(v["melhor"], SemPiora::Sim);
        assert_eq!(
            v["curto"].linha(),
            "sem piora: indeterminado (e1/livre/dx12: sessões insuficientes (4 de cada lado, no mínimo))"
        );
        assert_eq!(
            v_faltando["igual"],
            SemPiora::Indeterminado(vec!["falta medir dx11".into()])
        );
        // No texto do `decidir`, a linha vem logo depois da decisão.
        let t = texto_decisoes(&conj, &v);
        let linhas: Vec<&str> = t.lines().collect();
        let depois = |decisao: &str| {
            let i = linhas.iter().position(|l| l.ends_with(decisao)).unwrap();
            linhas[i + 1].trim_start()
        };
        assert!(
            depois("→ fora: piora").starts_with("sem piora: não (e1/livre/dx12: frametime p99 +4."),
            "{t}"
        );
        assert_eq!(depois("→ fora: sem ganho medido"), "sem piora: sim");
        // Sem veredito (nunca no `decidir`), o texto é o de antes.
        assert!(!texto_decisoes(&conj, &BTreeMap::new()).contains("sem piora"));
    }

    #[test]
    fn decisao_guarda_o_veredito_e_le_arquivo_antigo() {
        // `decisoes-conjuntas.json` de antes do veredito.
        let antigo = r#"{"decisao":"Promover","execucao":"decidir x","cena":"","cenas":["c"],"rodada":"limitrofe"}"#;
        let lido: Decidido = serde_json::from_str(antigo).unwrap();
        assert_eq!(lido.sem_piora, None);
        assert_eq!(lido.decisao, Decisao::Promover);
        let novo = |e: &[Efeito]| {
            Decidido::novo(Decisao::SemEfeito, e, "x".into(), "c".into(), Vec::new())
        };
        // Sem veredito, o campo nem aparece.
        let sem = serde_json::to_value(novo(&[])).unwrap();
        assert!(sem.get("sem_piora").is_none());
        // Com ele, o campo vai e volta, nas três formas.
        for (v, json) in [
            (SemPiora::Sim, json!("sim")),
            (
                SemPiora::Nao(vec!["dx11: oscilação +1.86%".into()]),
                json!({"nao": ["dx11: oscilação +1.86%"]}),
            ),
            (
                SemPiora::Indeterminado(vec!["falta medir dx11".into()]),
                json!({"indeterminado": ["falta medir dx11"]}),
            ),
        ] {
            let d = novo(&[]).com_sem_piora(v);
            let valor = serde_json::to_value(&d).unwrap();
            assert_eq!(valor["sem_piora"], json);
            assert_eq!(serde_json::from_value::<Decidido>(valor).unwrap(), d);
        }
    }

    #[test]
    fn exes_genericos_ainda_na_base() {
        let base = exes_da_base(JOGOS_REAL);
        assert!(!base.is_empty());
        for g in EXES_GENERICOS {
            assert!(
                base.iter().any(|e| e.eq_ignore_ascii_case(g)),
                "{g} saiu de regras/jogos.toml: atualize EXES_GENERICOS e o gatilho do IFEO"
            );
        }
        assert_eq!(exes_genericos_na_base(JOGOS_REAL), EXES_GENERICOS);
    }

    const SETTING_NOVA: ModeloSetting = ModeloSetting {
        nome: "teste_nova",
        id: 0x1234_5678,
        descricao: "Setting de teste (oculta, perfis predefinidos)",
        valores: &[("off", 0), ("on", 1)],
    };

    const MODELO_NOVA: ModeloRegra = ModeloRegra {
        id: "teste-nova-por-jogo",
        descricao: "Teste",
        escopo: "por_jogo",
        impacto_visual: "nenhum",
        motivo: "Teste.",
        quando: &[("jogo_competitivo", "true")],
        aplicar: &[("teste_nova", "on")],
        setting: Some(&SETTING_NOVA),
    };

    #[test]
    fn aplicar_texto() {
        let raiz = raiz_com_regras("aplicar-texto");
        let m = [
            // Rejulgamento Promover: a regra sai.
            Mudanca::Tirar {
                candidato: "sem-sync".into(),
                regra: "sync-desligado".into(),
                rodada: None,
            },
            // Rejulgamento SemEfeito: o motivo ganha a anotação.
            Mudanca::Anotar {
                candidato: "sem-filtragem-alto-desempenho".into(),
                regra: "filtragem-alto-desempenho".into(),
                campo: "motivo",
                texto: "Sem evidência de ganho no simulador (execuções x).".into(),
            },
            // Promoção com setting nova: `[[setting]]` e `[[regra]]`.
            Mudanca::Nova {
                candidato: "teste".into(),
                id: MODELO_NOVA.id.into(),
                bloco: bloco(&MODELO_NOVA, "medido"),
                setting: Some(("teste_nova".into(), bloco_setting(&SETTING_NOVA))),
                rodada: None,
            },
        ];
        // Validação que falha: nada gravado.
        assert!(aplicar_em(&raiz, &m, |_, _| Err("não carrega".into())).is_err());
        assert_eq!(
            std::fs::read_to_string(raiz.join(BASE_TOML)).unwrap(),
            BASE_REAL
        );
        let feitas = aplicar_em(&raiz, &m, crate::ambiente::validar_regras).unwrap();
        let s = std::fs::read_to_string(raiz.join(SETTINGS_TOML)).unwrap();
        let b = std::fs::read_to_string(raiz.join(BASE_TOML)).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert_eq!(feitas.len(), 4, "{feitas:?}");
        let base: toml::Value = toml::from_str(&b).unwrap();
        let regras = base["regra"].as_array().unwrap();
        let por_id = |id: &str| regras.iter().find(|r| r["id"].as_str() == Some(id));
        assert!(por_id("sync-desligado").is_none());
        assert!(
            por_id("filtragem-alto-desempenho").unwrap()["motivo"]
                .as_str()
                .unwrap()
                .ends_with("Sem evidência de ganho no simulador (execuções x).")
        );
        assert_eq!(
            por_id("teste-nova-por-jogo").unwrap()["aplicar"]["teste_nova"].as_str(),
            Some("on")
        );
        let cat: toml::Value = toml::from_str(&s).unwrap();
        let nova = cat["setting"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["nome"].as_str() == Some("teste_nova"))
            .unwrap();
        assert_eq!(nova["id"].as_integer(), Some(0x1234_5678));
        assert_eq!(nova["valores"]["on"].as_integer(), Some(1));
        // A `[[setting]]` nova fica junto das outras, antes do `[[sistema]]`.
        let i_nova = s.find("nome = \"teste_nova\"").unwrap();
        let i_sistema = s.find("[[sistema]]").unwrap();
        assert!(i_nova < i_sistema);
        // As outras regras continuam.
        assert!(por_id("baseline-baixa-latencia-ultra").is_some());
    }
}

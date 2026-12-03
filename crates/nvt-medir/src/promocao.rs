//! Promoção automática: o que o veredito do `auto` muda em `regras/base.toml`.
//!
//! - Candidato novo com **Promover**: o bloco `[[regra]]` do modelo dele,
//!   com a `evidencia` da execução (GPU, driver, cena e os ganhos medidos).
//! - Rejulgamento com **Promover** (sem a regra ficou melhor, confirmado): a
//!   regra sai.
//!
//! Tudo vai para `promocao.toml` na pasta da execução. Com `regras/` sem
//! mudanças pendentes no git, o kit também aplica em `regras/base.toml`
//! (texto, preservando comentários e a ordem); senão, só avisa.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

use crate::candidatos::{self, ModeloRegra};
use crate::relatorio::{self, Decisao, Efeito};

const BASE_TOML: &str = "regras/base.toml";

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

/// `texto` sem o bloco `[[regra]]` de id `id` (e as linhas em branco que
/// sobrarem). `None` se a regra não está lá.
pub fn sem_regra(texto: &str, id: &str) -> Option<String> {
    let linhas: Vec<&str> = texto.lines().collect();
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

/// `texto` com o bloco no fim.
pub fn com_regra(texto: &str, bloco: &str) -> String {
    let mut t = texto.trim_end().to_owned();
    t.push_str("\n\n");
    t.push_str(bloco);
    t
}

/// Ganhos da descoberta de um candidato, por estrato, para a evidência.
fn ganhos(execucao: &Path, candidato: &str) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    for (cenario, api, p) in relatorio::pastas_estratos(execucao) {
        let g = relatorio::sessoes(&p)?;
        let (Some(base), Some(cand)) = (g.get("base"), g.get(candidato)) else {
            continue;
        };
        if !matches!(relatorio::efeito(base, cand), Efeito::Melhora(_)) {
            continue;
        }
        let m = relatorio::melhoras(base, cand);
        if !m.is_empty() {
            let lista: Vec<String> = m
                .iter()
                .map(|(n, d)| format!("{n} {}", formatar_delta(*d)))
                .collect();
            v.push(format!("{cenario}/{api}: {}", lista.join(", ")));
        }
    }
    Ok(v)
}

fn formatar_delta(d: f64) -> String {
    format!("{d:+.1}%").replace('.', ",")
}

fn evidencia(execucao: &Path, candidato: &str) -> Result<String, String> {
    let meta: serde_json::Value = std::fs::read(execucao.join("meta.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let s = |k: &str| {
        meta.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_owned()
    };
    let uteis = meta.get("uteis").and_then(|v| v.as_u64()).unwrap_or(0);
    let nome = execucao
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(format!(
        "Simulador nvt-sim ({}), {}, driver {}, execução {nome}: {} sessões de {uteis} s por lado, teste U exato (p ≤ 1/70) e confirmação em sessões novas. {}.",
        s("cena"),
        s("gpu"),
        s("driver"),
        relatorio::MIN_SESSOES,
        ganhos(execucao, candidato)?.join("; ")
    ))
}

/// `regras/` sem mudanças pendentes no git?
fn regras_limpas() -> bool {
    Command::new("git")
        .args(["status", "--porcelain", "--", "regras"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.is_empty())
}

/// Gera `promocao.toml` e, com `regras/` limpo, aplica em `regras/base.toml`.
/// Devolve o texto para o relatório.
pub fn gerar(execucao: &Path, decisoes: &BTreeMap<String, Decisao>) -> Result<String, String> {
    let mut toml = String::from(
        "# Mudanças em regras/base.toml decididas por esta execução do nvt-medir auto.\n",
    );
    let mut novas: Vec<String> = Vec::new();
    let mut tirar: Vec<&'static str> = Vec::new();
    let mut a_mao: Vec<String> = Vec::new();
    for (nome, d) in decisoes {
        if *d != Decisao::Promover {
            continue;
        }
        let Some(c) = candidatos::candidato(nome) else {
            continue;
        };
        if let Some(r) = c.rejulga {
            let _ = writeln!(
                toml,
                "\n# tirar a regra `{r}` (sem ela ficou melhor: `{nome}`)"
            );
            tirar.push(r);
        } else if let Some(m) = c.regra {
            let b = bloco(m, &evidencia(execucao, nome)?);
            toml.push('\n');
            toml.push_str(&b);
            novas.push(b);
        } else {
            a_mao.push(nome.clone());
        }
    }
    std::fs::write(execucao.join("promocao.toml"), &toml)
        .map_err(|e| format!("promocao.toml: {e}"))?;

    let mut t = String::from("\n══ promoção ══\n");
    if novas.is_empty() && tirar.is_empty() && a_mao.is_empty() {
        t.push_str("nenhuma regra muda.\n");
        return Ok(t);
    }
    for n in &a_mao {
        let _ = writeln!(
            t,
            "{n}: promovido, mas sem modelo de regra; escreva a regra à mão."
        );
    }
    if novas.is_empty() && tirar.is_empty() {
        return Ok(t);
    }
    if !regras_limpas() {
        let _ = writeln!(
            t,
            "regras/ tem mudanças pendentes: nada aplicado; veja promocao.toml."
        );
        return Ok(t);
    }
    let mut texto = std::fs::read_to_string(BASE_TOML).map_err(|e| format!("{BASE_TOML}: {e}"))?;
    for r in &tirar {
        match sem_regra(&texto, r) {
            Some(x) => {
                texto = x;
                let _ = writeln!(t, "regra `{r}` tirada de {BASE_TOML}.");
            }
            None => {
                let _ = writeln!(t, "regra `{r}` não está em {BASE_TOML}.");
            }
        }
    }
    for b in &novas {
        texto = com_regra(&texto, b);
        if let Some(id) = b.lines().nth(1) {
            let _ = writeln!(t, "{id} acrescentada a {BASE_TOML}.");
        }
    }
    std::fs::write(BASE_TOML, texto).map_err(|e| format!("{BASE_TOML}: {e}"))?;
    t.push_str("rode `cargo test -p nv-tuner` e confira o `git diff regras/`.\n");
    Ok(t)
}

#[cfg(test)]
mod testes {
    use super::*;

    const BASE: &str = "\
versao_schema = 1

# ── Baseline ──

[[regra]]
id = \"a\"
descricao = \"A\"

[regra.aplicar]
x = \"on\"

[[regra]]
id = \"b\"
descricao = \"B\"

# ── Outra seção ──

[[regra]]
id = \"c\"
";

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
}

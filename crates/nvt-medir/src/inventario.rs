//! `nvt-medir inventario`: inventário das settings do driver NVIDIA (fase E0 do PRD,
//! §7.E) no registro `regras/varredura-inspector.md`.
//!
//! ```text
//! nvt-medir inventario --h <NvApiDriverSettings.h> --csn <CustomSettingNames.xml>
//!                      [--csn <arq>…] [--ref <Reference.xml>] [--saida <arq.md>]
//!                      [--fontes <fontes.md>] [--pretriagem <pretriagem.csv>]
//!                      [--usos <arq.csv>]
//! ```
//!
//! **Só lê o driver** (NVAPI: `EnumAvailableSettingIds`, `EnumAvailableSettingValues`,
//! `GetSettingNameFromId`, `EnumProfiles`/`EnumSettings`); não grava nada no driver nem no
//! registro do Windows, e o único arquivo escrito é o registro (`--saida`) ou, com
//! `--usos <arq.csv>`, só a lista dos perfis predefinidos que usam cada valor (evidência do
//! F13 na triagem E1; o registro não é regerado).
//!
//! - Universo = união das listas (`.h` e cada `CustomSettingNames.xml`) + **ocultas**: IDs
//!   que o driver conhece (pela enumeração de IDs ou por valor predefinido num perfil
//!   predefinido) fora das listas, e os das listas que a NVAPI pública recusa (-160). O
//!   `Reference.xml` dá nomes (de settings e de valores) e, pela política de fonte da
//!   triagem E1, seus valores **nomeados** contam como citáveis (fonte `ref`); valor cujo
//!   nome é só o número não conta ([`valor_nomeado`]).
//! - Filtros mecânicos: F0 (nenhuma prova no driver) e F1 (nenhum valor de fonte), as duas
//!   travas; F10 e F11 pelo que o repositório já mediu (`regras/base.toml` + catálogo,
//!   `regras/candidatos-drs.md` e `candidatos.rs`); F2–F9 vêm da pré-triagem como
//!   "provável", a confirmar na triagem manual (E1).
//! - Ao regerar, o desfecho escrito à mão é preservado (mescla por ID): só as linhas com
//!   desfecho `triagem: …` ou referência `mecânico: …` são recalculadas.
//!
//! Os arquivos de fonte são dados não confiáveis: lidos só como texto (XML sem DOCTYPE nem
//! ENTITY), e todo texto vindo deles é escapado antes de entrar na tabela.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use nvt_drs::{EntryOrigin, NvApi, Session, SettingValue};

use crate::candidatos;
use crate::opcao;
use crate::varredura::{self, MAXIMO_POR_LOTE};

const SAIDA_PADRAO: &str = "regras/varredura-inspector.md";
/// Lotes da varredura (E2), citados no cabeçalho.
const VARREDURA_RS: &str = "crates/nvt-medir/src/varredura.rs";
const FONTES_PADRAO: &str = "local/inspector/fontes.md";
const PRETRIAGEM_PADRAO: &str = "local/inspector/pretriagem.csv";
const BASE_TOML: &str = "regras/base.toml";
const CATALOGO_TOML: &str = "regras/settings.toml";
const JOGOS_TOML: &str = "regras/jogos.toml";
const CANDIDATOS_DRS: &str = "regras/candidatos-drs.md";
/// Seções de `candidatos-drs.md` que contam como "medido neste ciclo" (F10).
const CICLO: &str = "ciclo de 04/12";
/// Início da referência das linhas que saíram do F1 pela política de fonte da E1.
const REVISAO_FONTE: &str = "E1 (revisão da fonte)";
/// Máximo de valores por ID na triagem (PRD §7.E: "no máximo 3 por ID").
const VALORES_POR_ID: usize = 3;
/// Valores só de perfis exibidos por linha (os demais são resumidos).
const VALORES_DE_PERFIL_EXIBIDOS: usize = 6;
/// IDs fictícios do controle negativo: nenhuma prova pode responder por eles.
const CONTROLES: [u32; 4] = [0x1234_5678, 0xDEAD_BEEF, 0x0BAD_F00D, 0x7FFF_FFFE];
/// Filtros da pré-triagem que descartam (F7 não descarta: só restringe a forma por jogo;
/// F10 e F11 vêm do repositório).
const FILTROS_DESCARTE: [&str; 7] = ["F2", "F3", "F4", "F5", "F6", "F8", "F9"];

// ───────────────────────────────────────────────────────────────── valores

/// Valor de setting comparável (o `f32` entra pelos bits).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Valor {
    Dword(u32),
    Qword(u64),
    Float(u32),
    Texto(String),
    Binario(Vec<u8>),
}

impl Valor {
    fn de(v: &SettingValue) -> Self {
        match v {
            SettingValue::Dword(x) => Self::Dword(*x),
            SettingValue::Qword(x) => Self::Qword(*x),
            SettingValue::Float(x) => Self::Float(x.to_bits()),
            SettingValue::String(s) | SettingValue::WString(s) => Self::Texto(s.clone()),
            SettingValue::Binary(b) => Self::Binario(b.clone()),
        }
    }
}

impl fmt::Display for Valor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dword(v) => write!(f, "0x{v:08X}"),
            Self::Qword(v) => write!(f, "0x{v:016X}"),
            Self::Float(b) => write!(f, "{}f", f32::from_bits(*b)),
            Self::Texto(s) => write!(f, "\"{s}\""),
            Self::Binario(b) => {
                write!(f, "bin[{}]:", b.len())?;
                for x in b.iter().take(8) {
                    write!(f, "{x:02x}")?;
                }
                if b.len() > 8 {
                    f.write_str("…")?;
                }
                Ok(())
            }
        }
    }
}

// ───────────────────────────────────────────────────────────────── listas

/// Uma setting numa lista de fonte.
#[derive(Debug, Clone, Default, PartialEq)]
struct Entrada {
    nome: String,
    /// Macro do `.h` (sem `_ID`) ou vazio.
    simbolo: String,
    grupo: String,
    /// Valores com o nome que a fonte dá.
    valores: Vec<(Valor, String)>,
}

/// Uma fonte de lista (`.h`, um `CustomSettingNames.xml` ou o `Reference.xml`).
#[derive(Debug)]
struct Lista {
    /// `h`, `csn-<versão>` ou `ref`.
    rotulo: String,
    entradas: BTreeMap<u32, Entrada>,
}

fn limpa(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hex_u32(s: &str) -> Option<u32> {
    let t = s.trim();
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))?;
    u32::from_str_radix(t, 16).ok()
}

/// Número literal de C (`0x…`, decimal, com sufixo `U`/`L`).
fn literal_c(s: &str) -> Option<u32> {
    let t = s.trim().trim_end_matches(['u', 'U', 'l', 'L']);
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok();
    }
    t.parse::<i64>().ok().map(|v| v as u32)
}

/// `NvApiDriverSettings.h`: `enum ESetting` (IDs), `#define <MACRO>_STRING L"…"` (nomes),
/// `enum EValues_<MACRO>` (valores, sem `NUM_VALUES`/`DEFAULT`) e, nas settings de texto,
/// os `#define <MACRO>_<X> L"…"` (sem `_STRING` e `_ENV_VAR`).
fn ler_h(texto: &str) -> Result<BTreeMap<u32, Entrada>, String> {
    let sem_comentario = |l: &str| l.split("//").next().unwrap_or("").trim().to_string();
    let mut textos: BTreeMap<String, String> = BTreeMap::new();
    for l in texto.lines() {
        let l = l.trim();
        let Some(resto) = l.strip_prefix("#define") else {
            continue;
        };
        let resto = resto.trim_start();
        let Some((nome, valor)) = resto.split_once(char::is_whitespace) else {
            continue;
        };
        let valor = valor.trim();
        if let Some(v) = valor.strip_prefix("L\"") {
            if let Some(fim) = v.find('"') {
                textos.insert(nome.to_string(), v[..fim].to_string());
            }
        }
    }
    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut valores: BTreeMap<String, Vec<(Valor, String)>> = BTreeMap::new();
    let mut bloco: Option<String> = None;
    for l in texto.lines() {
        let l = sem_comentario(l);
        if bloco.is_none() {
            if let Some(r) = l.strip_prefix("enum ") {
                let nome = r.trim_end_matches('{').trim();
                bloco = Some(nome.to_string());
            }
            continue;
        }
        if l.starts_with("};") {
            bloco = None;
            continue;
        }
        let Some((membro, expr)) = l.split_once('=') else {
            continue;
        };
        let (membro, expr) = (membro.trim(), expr.trim().trim_end_matches(',').trim());
        let nome_bloco = bloco.as_deref().unwrap_or("");
        if nome_bloco == "ESetting" {
            if let (Some(m), Some(v)) = (membro.strip_suffix("_ID"), hex_u32(expr)) {
                if m != "INVALID_SETTING" {
                    ids.insert(m.to_string(), v);
                }
            }
        } else if let Some(macro_) = nome_bloco.strip_prefix("EValues_") {
            let curto = membro
                .strip_prefix(macro_)
                .and_then(|r| r.strip_prefix('_'))
                .unwrap_or(membro);
            if curto == "NUM_VALUES" || curto == "DEFAULT" {
                continue;
            }
            if let Some(v) = literal_c(expr) {
                valores
                    .entry(macro_.to_string())
                    .or_default()
                    .push((Valor::Dword(v), curto.to_string()));
            }
        }
    }
    if ids.is_empty() {
        return Err("nenhum ID em `enum ESetting`".into());
    }
    let mut saida = BTreeMap::new();
    for (macro_, id) in ids {
        let mut vals = valores.remove(&macro_).unwrap_or_default();
        if vals.is_empty() {
            let prefixo = format!("{macro_}_");
            for (k, v) in &textos {
                if let Some(x) = k.strip_prefix(&prefixo) {
                    if !x.ends_with("STRING") && !x.ends_with("ENV_VAR") {
                        vals.push((Valor::Texto(v.clone()), x.to_string()));
                    }
                }
            }
        }
        saida.insert(
            id,
            Entrada {
                nome: textos
                    .get(&format!("{macro_}_STRING"))
                    .map(|s| limpa(s))
                    .unwrap_or_default(),
                simbolo: macro_,
                grupo: String::new(),
                valores: vals,
            },
        );
    }
    Ok(saida)
}

fn desescapa_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('&') {
        out.push_str(&resto[..i]);
        let r = &resto[i..];
        let Some(fim) = r.find(';').filter(|&f| f <= 10) else {
            out.push('&');
            resto = &r[1..];
            continue;
        };
        let ent = &r[1..fim];
        let c = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                resto = &r[fim + 1..];
            }
            None => {
                out.push('&');
                resto = &r[1..];
            }
        }
    }
    out.push_str(resto);
    out
}

/// Blocos `<tag>…</tag>` (tag exata, sem atributos), na ordem.
fn blocos<'a>(texto: &'a str, tag: &str) -> Vec<&'a str> {
    let (abre, fecha) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut v = Vec::new();
    let mut resto = texto;
    while let Some(i) = resto.find(&abre) {
        let dentro = &resto[i + abre.len()..];
        let Some(f) = dentro.find(&fecha) else { break };
        v.push(&dentro[..f]);
        resto = &dentro[f + fecha.len()..];
    }
    v
}

fn campo(texto: &str, tag: &str) -> Option<String> {
    blocos(texto, tag).first().map(|s| limpa(&desescapa_xml(s)))
}

fn sem_comentarios_xml(texto: &str) -> String {
    let mut out = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find("<!--") {
        out.push_str(&resto[..i]);
        match resto[i..].find("-->") {
            Some(f) => resto = &resto[i + f + 3..],
            None => {
                resto = "";
                break;
            }
        }
    }
    out.push_str(resto);
    out
}

/// `CustomSettingNames.xml`/`Reference.xml` do NVIDIA Profile Inspector. ID repetido: fica
/// o primeiro, completando os valores se ele não tiver (como `scripts/extrair.py`).
fn ler_xml(texto: &str) -> Result<BTreeMap<u32, Entrada>, String> {
    if texto.contains("<!DOCTYPE") || texto.contains("<!ENTITY") {
        return Err("DOCTYPE/ENTITY recusado".into());
    }
    let texto = sem_comentarios_xml(texto);
    let mut saida: BTreeMap<u32, Entrada> = BTreeMap::new();
    for bloco in blocos(&texto, "CustomSetting") {
        let (valores_xml, resto) = match bloco.find("<SettingValues>") {
            Some(i) => {
                let fim = bloco[i..]
                    .find("</SettingValues>")
                    .map_or(bloco.len(), |f| i + f + "</SettingValues>".len());
                (&bloco[i..fim], format!("{}{}", &bloco[..i], &bloco[fim..]))
            }
            None => ("", bloco.to_string()),
        };
        let Some(id) = campo(&resto, "HexSettingID").and_then(|h| hex_u32(&h)) else {
            continue;
        };
        let valores: Vec<(Valor, String)> = blocos(valores_xml, "CustomSettingValue")
            .into_iter()
            .filter_map(|v| {
                let x = hex_u32(&campo(v, "HexValue")?)?;
                Some((
                    Valor::Dword(x),
                    campo(v, "UserfriendlyName").unwrap_or_default(),
                ))
            })
            .collect();
        match saida.get_mut(&id) {
            Some(e) => {
                if e.valores.is_empty() {
                    e.valores = valores;
                }
            }
            None => {
                saida.insert(
                    id,
                    Entrada {
                        nome: campo(&resto, "UserfriendlyName").unwrap_or_default(),
                        simbolo: String::new(),
                        grupo: campo(&resto, "GroupName").unwrap_or_default(),
                        valores,
                    },
                );
            }
        }
    }
    if saida.is_empty() {
        return Err("nenhum <CustomSetting> com <HexSettingID>".into());
    }
    Ok(saida)
}

// ───────────────────────────────────────────────────────────────── sha-256

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 (FIPS 180-4) dos bytes, em hex minúsculo: confere os arquivos de fonte contra o
/// `fontes.md` sem acrescentar dependência ao medidor.
fn sha256_hex(dados: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = dados.to_vec();
    let bits = (dados.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for bloco in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, c) in bloco.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let [a, b, c, d, e, f, g, hh] = v;
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().fold(String::new(), |mut s, x| {
        let _ = write!(s, "{x:08x}");
        s
    })
}

// ───────────────────────────────────────────────────────────────── fontes.md

/// Linha da tabela "Arquivos" do `fontes.md`.
#[derive(Debug, Clone, PartialEq)]
struct FonteCitada {
    local: String,
    url: String,
    origem: String,
    sha256: String,
}

/// Células de uma linha de tabela Markdown (`|` escapado como `\|` não separa).
fn celulas(linha: &str) -> Vec<String> {
    let t = linha.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut v = Vec::new();
    let mut atual = String::new();
    let mut escape = false;
    for c in t.chars() {
        if escape {
            if c != '|' {
                atual.push('\\');
            }
            atual.push(c);
            escape = false;
        } else if c == '\\' {
            escape = true;
        } else if c == '|' {
            v.push(atual.trim().to_string());
            atual.clear();
        } else {
            atual.push(c);
        }
    }
    if escape {
        atual.push('\\');
    }
    v.push(atual.trim().to_string());
    v
}

fn ler_fontes_md(texto: &str) -> Vec<FonteCitada> {
    texto
        .lines()
        .filter(|l| l.trim_start().starts_with("| `"))
        .filter_map(|l| {
            let c = celulas(l);
            let sha = c.get(4)?.trim_matches('`').to_string();
            (sha.len() == 64 && sha.chars().all(|x| x.is_ascii_hexdigit())).then(|| FonteCitada {
                local: c[0].trim_matches('`').to_string(),
                url: c.get(1).cloned().unwrap_or_default(),
                origem: c.get(2).cloned().unwrap_or_default(),
                sha256: sha.to_ascii_lowercase(),
            })
        })
        .collect()
}

fn citacao_de<'a>(fontes: &'a [FonteCitada], arquivo: &Path) -> Option<&'a FonteCitada> {
    let caminho = arquivo.to_string_lossy().replace('\\', "/");
    fontes
        .iter()
        .find(|f| caminho.ends_with(&f.local.replace('\\', "/")))
}

/// Commit (40 hex) citado na URL.
fn commit_da_url(url: &str) -> Option<&str> {
    url.split('/')
        .find(|p| p.len() == 40 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

// ───────────────────────────────────────────────────────────────── pré-triagem (CSV)

/// CSV (RFC 4180: aspas, `""`, quebras de linha dentro de aspas).
fn ler_csv(texto: &str) -> Vec<Vec<String>> {
    let mut linhas = Vec::new();
    let mut linha = Vec::new();
    let mut campo_ = String::new();
    let mut aspas = false;
    let mut it = texto.chars().peekable();
    while let Some(c) = it.next() {
        if aspas {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    campo_.push('"');
                    it.next();
                } else {
                    aspas = false;
                }
            } else {
                campo_.push(c);
            }
            continue;
        }
        match c {
            '"' => aspas = true,
            ',' => linha.push(std::mem::take(&mut campo_)),
            '\r' => {}
            '\n' => {
                linha.push(std::mem::take(&mut campo_));
                linhas.push(std::mem::take(&mut linha));
            }
            _ => campo_.push(c),
        }
    }
    if !campo_.is_empty() || !linha.is_empty() {
        linha.push(campo_);
        linhas.push(linha);
    }
    linhas
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Pre {
    filtro: String,
    interesse: String,
    lote: String,
    justificativa: String,
}

fn ler_pretriagem(texto: &str) -> Result<BTreeMap<u32, Pre>, String> {
    let linhas = ler_csv(texto.trim_start_matches('\u{feff}'));
    let Some(cab) = linhas.first() else {
        return Err("pré-triagem vazia".into());
    };
    let col = |n: &str| {
        cab.iter()
            .position(|c| c == n)
            .ok_or_else(|| format!("pré-triagem sem a coluna {n}"))
    };
    let (ci, cf, cint, cl, cj) = (
        col("id")?,
        col("filtro")?,
        col("interesse")?,
        col("lote_sugerido")?,
        col("justificativa")?,
    );
    let pega = |l: &Vec<String>, i: usize| l.get(i).map(|s| limpa(s)).unwrap_or_default();
    Ok(linhas[1..]
        .iter()
        .filter_map(|l| {
            let id = hex_u32(l.get(ci)?)?;
            Some((
                id,
                Pre {
                    filtro: pega(l, cf),
                    interesse: pega(l, cint),
                    lote: pega(l, cl),
                    justificativa: pega(l, cj),
                },
            ))
        })
        .collect())
}

// ───────────────────────────────────────────────────────────────── o que o repositório mediu

#[derive(Debug, Clone, Default, PartialEq)]
struct Medido {
    /// F10: setting de regra ativa ou medida neste ciclo.
    f10: Vec<String>,
    /// F11: candidato arquivado antes do ciclo (não conta como medido).
    f11: Vec<String>,
    /// Outras menções (candidato não medido, item do catálogo julgado no ciclo).
    notas: Vec<String>,
}

/// Linhas de tabela das seções `## …` de `candidatos-drs.md` cujo título cita o ciclo,
/// com o título.
fn tabelas_do_ciclo(md: &str) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = Vec::new();
    let mut atual: Option<usize> = None;
    for l in md.lines() {
        if let Some(t) = l.strip_prefix("## ") {
            atual = t.contains(CICLO).then(|| {
                v.push((t.trim().to_string(), Vec::new()));
                v.len() - 1
            });
            continue;
        }
        if let Some(i) = atual {
            if l.trim_start().starts_with('|') {
                v[i].1.push(celulas(l).join("\u{1f}"));
            }
        }
    }
    v
}

/// Decisão (última célula não vazia) da linha cuja 1ª ou 2ª célula é `` `nome` ``.
fn decisao_no_ciclo(tabelas: &[(String, Vec<String>)], nome: &str) -> Option<(String, String)> {
    let alvo = format!("`{nome}`");
    tabelas.iter().find_map(|(titulo, linhas)| {
        linhas.iter().find_map(|l| {
            let c: Vec<&str> = l.split('\u{1f}').collect();
            (c.iter().take(2).any(|x| *x == alvo)).then(|| {
                let d = c.iter().rev().find(|x| !x.is_empty()).unwrap_or(&"");
                (titulo.clone(), (*d).to_string())
            })
        })
    })
}

#[derive(Debug, Clone)]
struct ItemCatalogo {
    id: u32,
    valores: BTreeMap<String, i64>,
}

fn ler_catalogo(texto: &str) -> Result<BTreeMap<String, ItemCatalogo>, String> {
    let v: toml::Value = toml::from_str(texto).map_err(|e| format!("{CATALOGO_TOML}: {e}"))?;
    Ok(v.get("setting")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let nome = s.get("nome")?.as_str()?.to_string();
            let id = u32::try_from(s.get("id")?.as_integer()?).ok()?;
            let valores = s
                .get("valores")
                .and_then(|x| x.as_table())
                .map(|t| {
                    t.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_integer()?)))
                        .collect()
                })
                .unwrap_or_default();
            Some((nome, ItemCatalogo { id, valores }))
        })
        .collect())
}

/// Regra ativa: id e `[(setting do catálogo, valor simbólico)]` do `aplicar`.
type Regra = (String, Vec<(String, String)>);

fn ler_regras(texto: &str) -> Result<Vec<Regra>, String> {
    let v: toml::Value = toml::from_str(texto).map_err(|e| format!("{BASE_TOML}: {e}"))?;
    Ok(v.get("regra")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let id = r.get("id")?.as_str()?.to_string();
            let aplicar = r
                .get("aplicar")
                .and_then(|a| a.as_table())
                .map(|t| {
                    t.iter()
                        .map(|(k, v)| {
                            let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                            (k.clone(), s)
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some((id, aplicar))
        })
        .collect())
}

fn medidos(
    regras_toml: &str,
    catalogo_toml: &str,
    candidatos_md: &str,
) -> Result<BTreeMap<u32, Medido>, String> {
    let catalogo = ler_catalogo(catalogo_toml)?;
    let tabelas = tabelas_do_ciclo(candidatos_md);
    let secao = |t: &str| format!("{CANDIDATOS_DRS} §{t}");
    let mut m: BTreeMap<u32, Medido> = BTreeMap::new();
    for (regra, aplicar) in ler_regras(regras_toml)? {
        let julgamento = decisao_no_ciclo(&tabelas, &regra).map_or_else(
            || "sem rejulgamento no ciclo".to_string(),
            |(t, d)| format!("rejulgamento: {d} ({})", secao(&t)),
        );
        for (nome, valor) in aplicar {
            let Some(item) = catalogo.get(&nome) else {
                continue;
            };
            let num = item
                .valores
                .get(&valor)
                .map_or_else(String::new, |v| format!(" = 0x{:08X}", *v as u32));
            m.entry(item.id).or_default().f10.push(format!(
                "regra ativa `{regra}` (`{nome}` = `{valor}`{num}; {BASE_TOML}), {julgamento}"
            ));
        }
    }
    for c in candidatos::todos() {
        let ajustes = c.settings_drs();
        if ajustes.is_empty() {
            continue;
        }
        let no_ciclo = decisao_no_ciclo(&tabelas, c.nome);
        for (id, valor, teste) in ajustes {
            let valor = valor.map_or_else(|| "padrão do driver".into(), |v| format!("0x{v:08X}"));
            let perfil = if teste {
                "perfil de teste"
            } else {
                "perfil base"
            };
            let e = m.entry(id).or_default();
            if c.arquivado {
                e.f11.push(format!(
                    "`{}` = {valor} ({perfil}; arquivado em candidatos.rs, medido antes do ciclo)",
                    c.nome
                ));
            } else if let Some((t, d)) = &no_ciclo {
                e.f10.push(format!(
                    "medido no ciclo: `{}` = {valor} ({perfil}) → {d} ({})",
                    c.nome,
                    secao(t)
                ));
            } else {
                e.notas.push(format!(
                    "candidato `{}` = {valor} em candidatos.rs, sem medição no ciclo",
                    c.nome
                ));
            }
        }
    }
    for (nome, item) in &catalogo {
        if let Some((t, d)) = decisao_no_ciclo(&tabelas, nome) {
            m.entry(item.id)
                .or_default()
                .notas
                .push(format!("catálogo `{nome}` no ciclo: {d} ({})", secao(&t)));
        }
    }
    Ok(m)
}

/// Jogos competitivos de `regras/jogos.toml`: `(nome, exes em minúsculas)`.
fn ler_jogos(texto: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let v: toml::Value = toml::from_str(texto).map_err(|e| format!("{JOGOS_TOML}: {e}"))?;
    Ok(v.get("jogo")
        .and_then(|j| j.as_array())
        .into_iter()
        .flatten()
        .filter_map(|j| {
            let nome = j.get("nome")?.as_str()?.to_string();
            let exes = j
                .get("executaveis")?
                .as_array()?
                .iter()
                .filter_map(|e| e.as_str().map(str::to_lowercase))
                .collect();
            Some((nome, exes))
        })
        .collect())
}

fn exe_de(app: &str) -> String {
    app.rsplit(['/', '\\']).next().unwrap_or(app).to_lowercase()
}

// ───────────────────────────────────────────────────────────────── driver

/// Resposta de `EnumAvailableSettingValues`.
#[derive(Debug, Clone, PartialEq)]
enum Resposta {
    Valores {
        padrao: Option<Valor>,
        valores: Vec<Valor>,
    },
    /// -160 (`NVAPI_SETTING_NOT_FOUND`).
    NaoAchada,
    Erro(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Perfil {
    /// Nome do perfil no driver (só para a evidência do `--usos`).
    nome: String,
    predefinido: bool,
    /// Índice em `jogos` quando o perfil tem o exe de um jogo competitivo.
    jogo: Option<usize>,
}

/// Valor de um ID num perfil.
#[derive(Debug, Clone, PartialEq)]
struct Uso {
    perfil: usize,
    /// Valor predefinido pela NVIDIA (`isPredefinedValid`).
    predefinido: Option<Valor>,
}

/// Valor do ID no perfil base hoje.
#[derive(Debug, Clone, PartialEq)]
struct NaBase {
    atual: Valor,
    predefinido: Option<Valor>,
}

/// Tudo o que o inventário leu do driver (sem a NVAPI, para os testes montarem à mão).
#[derive(Debug, Clone, PartialEq)]
struct Driver {
    versao: String,
    gpu: String,
    /// Enumerações de IDs (interna e pública); `Err` = entrada ausente ou falha.
    ids_interna: Result<BTreeSet<u32>, String>,
    ids_publica: Result<BTreeSet<u32>, String>,
    respostas: BTreeMap<u32, Resposta>,
    /// `GetSettingNameFromId` (interna, depois pública).
    nomes: BTreeMap<u32, String>,
    /// Nomes que `EnumSettings` devolveu na varredura.
    nomes_perfis: BTreeMap<u32, String>,
    perfis: Vec<Perfil>,
    usos: BTreeMap<u32, Vec<Uso>>,
    base: BTreeMap<u32, NaBase>,
    nome_base: String,
    jogos: Vec<String>,
    /// Controles negativos: ID e as provas que (indevidamente) responderam.
    controles: Vec<(u32, Vec<String>)>,
}

impl Driver {
    fn em(&self, conjunto: &Result<BTreeSet<u32>, String>, id: u32) -> bool {
        conjunto.as_ref().is_ok_and(|s| s.contains(&id))
    }

    /// Perfis predefinidos com valor predefinido pela NVIDIA para o ID.
    fn usos_predefinidos(&self, id: u32) -> impl Iterator<Item = (&Uso, &Valor)> {
        self.usos
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|u| self.perfis[u.perfil].predefinido)
            .filter_map(|u| u.predefinido.as_ref().map(|v| (u, v)))
    }

    /// Provas de existência do ID no driver.
    fn provas(&self, id: u32) -> Vec<String> {
        let mut p = Vec::new();
        if self.em(&self.ids_interna, id) {
            p.push("enum interna".to_string());
        }
        if self.em(&self.ids_publica, id) {
            p.push("enum pública".to_string());
        }
        if let Some(Resposta::Valores { valores, .. }) = self.respostas.get(&id) {
            p.push(format!("valores ({})", valores.len()));
        }
        if self.nomes.contains_key(&id) {
            p.push("nome".to_string());
        }
        let n = self.usos_predefinidos(id).count();
        if n > 0 {
            p.push(format!("perfis predefinidos {n}"));
        }
        p
    }

    /// A NVAPI pública recusa o ID (fora da enumeração pública e -160 nos valores).
    fn publica_recusa(&self, id: u32) -> bool {
        self.ids_publica.is_ok()
            && !self.em(&self.ids_publica, id)
            && matches!(self.respostas.get(&id), Some(Resposta::NaoAchada) | None)
    }
}

fn ler_driver(
    candidatos: &BTreeSet<u32>,
    jogos: &[(String, Vec<String>)],
) -> Result<Driver, String> {
    let api = NvApi::load().map_err(|e| format!("NVAPI: {e}"))?;
    let versao = api
        .driver_version()
        .map(|v| format!("{v} ({})", v.branch))
        .map_err(|e| e.to_string())?;
    let gpu = api
        .physical_gpus()
        .map_err(|e| e.to_string())?
        .iter()
        .map(|g| g.name.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let conjunto = |o: EntryOrigin| {
        api.available_setting_ids_via(o)
            .map(|v| v.into_iter().collect::<BTreeSet<u32>>())
            .map_err(|e| e.to_string())
    };
    let ids_interna = conjunto(EntryOrigin::Internal);
    let ids_publica = conjunto(EntryOrigin::Public);

    let s = Session::open(&api).map_err(|e| format!("sessão DRS: {e}"))?;
    let scan = s
        .scan_profiles()
        .map_err(|e| format!("varredura dos perfis: {e}"))?;
    let base = s.base_profile().map_err(|e| e.to_string())?;
    let nome_base = s.profile_info(base).map_err(|e| e.to_string())?.name;
    let na_base = s
        .enum_settings(base)
        .map_err(|e| format!("perfil base: {e}"))?
        .into_iter()
        .map(|t| {
            (
                t.id,
                NaBase {
                    atual: Valor::de(&t.value),
                    predefinido: t.predefined.as_ref().map(Valor::de),
                },
            )
        })
        .collect();

    let perfis = scan
        .profiles
        .iter()
        .map(|p| Perfil {
            nome: p.name.clone(),
            predefinido: p.is_predefined,
            jogo: jogos
                .iter()
                .position(|(_, exes)| p.apps.iter().any(|a| exes.contains(&exe_de(a)))),
        })
        .collect();
    let usos: BTreeMap<u32, Vec<Uso>> = scan
        .by_id
        .iter()
        .map(|(id, us)| {
            let v = us
                .iter()
                .map(|u| Uso {
                    perfil: u.profile,
                    predefinido: u.predefined.as_ref().map(Valor::de),
                })
                .collect();
            (*id, v)
        })
        .collect();

    let mut todos: BTreeSet<u32> = candidatos.clone();
    for c in [&ids_interna, &ids_publica].into_iter().flatten() {
        todos.extend(c);
    }
    todos.extend(usos.keys());
    todos.extend(CONTROLES);
    let mut respostas = BTreeMap::new();
    let mut nomes = BTreeMap::new();
    for &id in &todos {
        let r = match api.available_setting_values(id) {
            Ok(Some(a)) => Resposta::Valores {
                padrao: a.default.as_ref().map(Valor::de),
                valores: a.values.iter().map(Valor::de).collect(),
            },
            Ok(None) => Resposta::NaoAchada,
            Err(e) => Resposta::Erro(e.to_string()),
        };
        respostas.insert(id, r);
        if let Some(n) = api.setting_name(id) {
            nomes.insert(id, n);
        }
    }
    let mut d = Driver {
        versao,
        gpu,
        ids_interna,
        ids_publica,
        respostas,
        nomes,
        nomes_perfis: scan.names.clone(),
        perfis,
        usos,
        base: na_base,
        nome_base,
        jogos: jogos.iter().map(|(n, _)| n.clone()).collect(),
        controles: Vec::new(),
    };
    d.controles = CONTROLES.iter().map(|&c| (c, d.provas(c))).collect();
    Ok(d)
}

// ───────────────────────────────────────────────────────────────── linhas

/// Um valor citável de um ID, com as fontes.
#[derive(Debug, Clone, PartialEq)]
struct Citado {
    valor: Valor,
    nome: String,
    /// `h`, `csn-…`, `drv` (EnumAvailableSettingValues).
    fontes: Vec<String>,
    /// Perfis predefinidos com este valor predefinido pela NVIDIA.
    perfis: usize,
    /// Jogos competitivos (nomes) cujos perfis têm este valor.
    jogos: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Linha {
    id: u32,
    nome: String,
    fontes: String,
    oculta: bool,
    existe: bool,
    prova: String,
    padrao: Option<Valor>,
    padrao_fonte: &'static str,
    base_atual: Option<Valor>,
    citados: Vec<Citado>,
    /// Valores só de perfis que não couberam na célula: (quantos, perfis).
    ocultos_na_celula: (usize, usize),
    desfecho: String,
    referencia: String,
    /// Pares (ID, valor) fora do padrão e do valor da base: todos e os até 3 priorizados.
    pares: usize,
    pares_prioritarios: usize,
}

#[derive(Debug, Default)]
struct Entradas {
    listas: Vec<Lista>,
    referencia: Option<Lista>,
    pre: BTreeMap<u32, Pre>,
    medidos: BTreeMap<u32, Medido>,
}

impl Entradas {
    /// IDs das listas (`.h` e `CustomSettingNames.xml`), sem o `Reference.xml`.
    fn ids_listas(&self) -> BTreeSet<u32> {
        self.listas
            .iter()
            .flat_map(|l| l.entradas.keys().copied())
            .collect()
    }
}

/// Valor do `Reference.xml` com nome ou semântica (política de fonte da E1): o nome não é
/// só o número (`0x00000001`, `5`, `0.60`, `Value 0x00000004`, `50 [Default]`).
fn valor_nomeado(nome: &str) -> bool {
    let n = limpa(nome);
    let mut t = n.as_str();
    if t.to_ascii_lowercase().ends_with("[default]") {
        t = t[..t.len() - "[default]".len()].trim_end();
    }
    let t = t.strip_prefix("Value ").unwrap_or(t).trim();
    !t.is_empty() && hex_u32(t).is_none() && t.parse::<f64>().is_err()
}

/// Nome de valor pelas fontes (listas, depois o `Reference.xml`).
fn nome_do_valor(e: &Entradas, id: u32, v: &Valor) -> String {
    e.listas
        .iter()
        .chain(e.referencia.iter())
        .filter_map(|l| l.entradas.get(&id))
        .flat_map(|x| x.valores.iter())
        .find(|(x, n)| x == v && !n.is_empty())
        .map(|(_, n)| limpa(n))
        .unwrap_or_default()
}

fn montar(e: &Entradas, d: &Driver) -> Vec<Linha> {
    let listas = e.ids_listas();
    let mut universo = listas.clone();
    let conhecidos: BTreeSet<u32> = {
        let mut s = BTreeSet::new();
        for c in [&d.ids_interna, &d.ids_publica].into_iter().flatten() {
            s.extend(c);
        }
        s.extend(
            d.usos
                .keys()
                .filter(|&&id| d.usos_predefinidos(id).next().is_some()),
        );
        s
    };
    universo.extend(&conhecidos);
    if let Some(r) = &e.referencia {
        // Do Reference.xml só entra o que tiver prova no driver (F0 vale como trava).
        universo.extend(r.entradas.keys().filter(|&&id| !d.provas(id).is_empty()));
    }
    universo
        .iter()
        .map(|&id| linha(e, d, id, &listas))
        .collect()
}

/// Acrescenta `fonte` ao valor citado (ou o valor novo).
fn cita(citados: &mut Vec<Citado>, valor: &Valor, fonte: &str, nome: String) {
    match citados.iter_mut().find(|c| &c.valor == valor) {
        Some(c) => {
            if !c.fontes.iter().any(|f| f == fonte) {
                c.fontes.push(fonte.to_string());
            }
        }
        None => citados.push(Citado {
            valor: valor.clone(),
            nome,
            fontes: vec![fonte.to_string()],
            perfis: 0,
            jogos: Vec::new(),
        }),
    }
}

fn linha(e: &Entradas, d: &Driver, id: u32, listas: &BTreeSet<u32>) -> Linha {
    // Nomes por fonte, juntando iguais (sem diferenciar maiúsculas).
    let mut nomes: Vec<(String, Vec<String>)> = Vec::new();
    let mut junta = |nome: String, fonte: &str| {
        if nome.is_empty() {
            return;
        }
        match nomes
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(&nome))
        {
            Some((_, f)) => f.push(fonte.to_string()),
            None => nomes.push((nome, vec![fonte.to_string()])),
        }
    };
    let mut fontes = Vec::new();
    for l in e.listas.iter().chain(e.referencia.iter()) {
        if let Some(x) = l.entradas.get(&id) {
            fontes.push(l.rotulo.clone());
            let n = if x.simbolo.is_empty() {
                x.nome.clone()
            } else {
                format!("{} [{}]", x.nome, x.simbolo)
            };
            junta(n, &l.rotulo);
        }
    }
    if let Some(n) = d.nomes.get(&id).or_else(|| d.nomes_perfis.get(&id)) {
        junta(limpa(n), "drv");
    }
    let nome = nomes
        .iter()
        .map(|(n, f)| format!("{n} ({})", f.join(", ")))
        .collect::<Vec<_>>()
        .join(" · ");

    let provas = d.provas(id);
    let existe = !provas.is_empty();
    let fora_das_listas = !listas.contains(&id);
    let recusa = existe && d.publica_recusa(id);
    let oculta = existe && (fora_das_listas || recusa);
    let mut prova = if existe {
        format!("sim: {}", provas.join(", "))
    } else {
        "não".to_string()
    };
    if recusa {
        prova.push_str("; pública: -160");
    }
    if let Some(Resposta::Erro(er)) = d.respostas.get(&id) {
        let _ = write!(prova, "; valores: erro {er}");
    }

    // Padrão do driver e valor do perfil base hoje.
    let (padrao, padrao_fonte) = match d.respostas.get(&id) {
        Some(Resposta::Valores {
            padrao: Some(p), ..
        }) => (Some(p.clone()), "drv"),
        _ => match d.base.get(&id).and_then(|b| b.predefinido.clone()) {
            Some(p) => (Some(p), "perfil base, predefinido"),
            None => (None, ""),
        },
    };
    let base_atual = d
        .base
        .get(&id)
        .map(|b| b.atual.clone())
        .filter(|v| Some(v) != padrao.as_ref());

    // Valores citáveis.
    let mut citados: Vec<Citado> = Vec::new();
    for l in &e.listas {
        for (v, n) in l.entradas.get(&id).into_iter().flat_map(|x| &x.valores) {
            cita(&mut citados, v, &l.rotulo, limpa(n));
        }
    }
    // Valores nomeados do Reference.xml (política de fonte da E1: fonte identificável
    // citada, com commit e sha-256 no cabeçalho); valor só com o número não conta.
    if let Some(r) = &e.referencia {
        for (v, n) in r.entradas.get(&id).into_iter().flat_map(|x| &x.valores) {
            if valor_nomeado(n) {
                cita(&mut citados, v, &r.rotulo, limpa(n));
            }
        }
    }
    if let Some(Resposta::Valores { valores, .. }) = d.respostas.get(&id) {
        for v in valores {
            cita(&mut citados, v, "drv", String::new());
        }
    }
    for (u, v) in d.usos_predefinidos(id) {
        cita(&mut citados, v, "perfis", String::new());
        if let Some(c) = citados.iter_mut().find(|c| &c.valor == v) {
            c.perfis += 1;
            if let Some(j) = d.perfis[u.perfil].jogo {
                let nome = &d.jogos[j];
                if !c.jogos.contains(nome) {
                    c.jogos.push(nome.clone());
                }
            }
        }
    }
    for c in &mut citados {
        if c.nome.is_empty() {
            c.nome = nome_do_valor(e, id, &c.valor);
        }
        c.fontes.retain(|f| f != "perfis");
    }
    // Ordem: mais jogos, mais perfis, depois a ordem das fontes.
    citados.sort_by(|a, b| {
        b.jogos
            .len()
            .cmp(&a.jogos.len())
            .then(b.perfis.cmp(&a.perfis))
    });
    let fora =
        |c: &&Citado| Some(&c.valor) != padrao.as_ref() && Some(&c.valor) != base_atual.as_ref();
    let pares = citados.iter().filter(fora).count();
    let pares_prioritarios = pares.min(VALORES_POR_ID);
    // Valores só de perfis além dos primeiros ficam resumidos na célula.
    let mut so_perfis = 0usize;
    let mut ocultos = (0usize, 0usize);
    citados.retain(|c| {
        if !c.fontes.is_empty() {
            return true;
        }
        so_perfis += 1;
        if so_perfis <= VALORES_DE_PERFIL_EXIBIDOS
            || Some(&c.valor) == padrao.as_ref()
            || Some(&c.valor) == base_atual.as_ref()
        {
            true
        } else {
            ocultos.0 += 1;
            ocultos.1 += c.perfis;
            false
        }
    });
    let tem_valor = !citados.is_empty() || ocultos.0 > 0;

    // Desfecho mecânico.
    let medido = e.medidos.get(&id).cloned().unwrap_or_default();
    let pre = e.pre.get(&id);
    let mut notas: Vec<String> = Vec::new();
    if !medido.f10.is_empty() {
        notas.push(format!("F10: {}", medido.f10.join("; ")));
    }
    if !medido.f11.is_empty() {
        notas.push(format!(
            "F11: {} — não conta como medida; volta a lote se passar F0–F9",
            medido.f11.join("; ")
        ));
    }
    notas.extend(medido.notas.iter().cloned());
    let (desfecho, referencia) = if !existe {
        (
            "descartada: F0".to_string(),
            "mecânico: F0 — nenhuma prova no driver (fora das duas enumerações de IDs, \
             EnumAvailableSettingValues -160, sem nome e sem valor predefinido em perfil predefinido)"
                .to_string(),
        )
    } else if !tem_valor {
        let n_ref = e
            .referencia
            .as_ref()
            .and_then(|r| r.entradas.get(&id))
            .map_or(0, |x| x.valores.len());
        let mut r = "mecânico: F1 — sem valor de fonte (nem enum do .h, nem XML, nem \
                     EnumAvailableSettingValues, nem valor predefinido em perfil predefinido, \
                     nem valor nomeado do Reference.xml)"
            .to_string();
        if n_ref > 0 {
            let _ = write!(
                r,
                "; o Reference.xml lista {n_ref} valor(es) só com o número, sem nome: não contam"
            );
        }
        ("descartada: F1".to_string(), r)
    } else if let Some(p) = pre.filter(|p| FILTROS_DESCARTE.contains(&p.filtro.as_str())) {
        let mut r = format!("pré-triagem: {}", p.justificativa);
        for n in &notas {
            let _ = write!(r, "; {n}");
        }
        (format!("triagem: provável {}", p.filtro), r)
    } else if !medido.f10.is_empty() {
        let mut r = format!("mecânico: F10 — {}", medido.f10.join("; "));
        for n in notas.iter().skip(1) {
            let _ = write!(r, "; {n}");
        }
        ("já medida".to_string(), r)
    } else {
        let mut d_ = match pre {
            Some(p) if !p.lote.is_empty() => format!(
                "triagem: candidata (lote {}{})",
                p.lote,
                if p.interesse.is_empty() {
                    String::new()
                } else {
                    format!(", interesse {}", p.interesse)
                }
            ),
            Some(p) if p.filtro == "F7" => "triagem: candidata (F7: só por jogo)".to_string(),
            Some(_) => "triagem: candidata".to_string(),
            None => "triagem: sem pré-triagem".to_string(),
        };
        if pares == 0 {
            d_.push_str(" — nenhum valor fora do padrão/base");
        }
        let mut r = match pre {
            Some(p) => format!("pré-triagem: {}", p.justificativa),
            None => "pré-triagem: — (ID só do driver, fora das listas e do Reference.xml)".into(),
        };
        if pre.is_some_and(|p| p.filtro == "F7") {
            r.push_str("; F7: energia/clock, medir só na forma por jogo");
        }
        for n in &notas {
            let _ = write!(r, "; {n}");
        }
        (d_, r)
    };

    let mut fontes_txt = fontes.join(", ");
    if fontes_txt.is_empty() {
        fontes_txt = "driver".into();
    }
    if oculta {
        fontes_txt.push_str(" · oculta");
    }
    Linha {
        id,
        nome,
        fontes: fontes_txt,
        oculta,
        existe,
        prova,
        padrao,
        padrao_fonte,
        base_atual,
        citados,
        ocultos_na_celula: ocultos,
        desfecho,
        referencia,
        pares,
        pares_prioritarios,
    }
}

// ───────────────────────────────────────────────────────────────── mescla e render

/// Desfecho recalculado a cada geração (os demais são do executor e ficam).
fn eh_automatico(desfecho: &str, referencia: &str) -> bool {
    desfecho.starts_with("triagem:") || referencia.starts_with("mecânico:")
}

/// Desfechos escritos à mão no registro anterior: ID → (desfecho, referência, linha).
fn anteriores(md: &str) -> BTreeMap<u32, (String, String, String)> {
    md.lines()
        .filter(|l| l.starts_with("| `0x") || l.starts_with("| 0x"))
        .filter_map(|l| {
            let c = celulas(l);
            let id = hex_u32(c.first()?.trim_matches('`'))?;
            let (des, refe) = (c.get(6)?.clone(), c.get(7)?.clone());
            (!eh_automatico(&des, &refe)).then(|| (id, (des, refe, l.to_string())))
        })
        .collect()
}

/// Texto de fonte não confiável dentro de uma célula: sem quebra, `|` e HTML escapados.
fn cel(s: &str) -> String {
    limpa(s)
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Célula lida do próprio registro (`celulas` tirou o escape de `|`): devolve o escape.
fn cel_crua(s: &str) -> String {
    limpa(s).replace('|', "\\|")
}

fn celula_valores(l: &Linha) -> String {
    let mut partes: Vec<String> = l
        .citados
        .iter()
        .map(|c| {
            let mut s = c.valor.to_string();
            // O Reference.xml dá a ocultas sem nome o próprio número como nome do valor.
            if !c.nome.is_empty() && !c.nome.eq_ignore_ascii_case(&s) {
                let _ = write!(s, " {}", c.nome);
            }
            let mut f = c.fontes.clone();
            if c.perfis > 0 {
                f.push(format!("perfis {}", c.perfis));
            }
            if !c.jogos.is_empty() {
                f.push(format!("jogos {}: {}", c.jogos.len(), c.jogos.join(", ")));
            }
            let _ = write!(s, " ({})", f.join("; "));
            if Some(&c.valor) == l.padrao.as_ref() {
                s.push_str(" [padrão]");
            }
            if Some(&c.valor) == l.base_atual.as_ref() {
                s.push_str(" [base]");
            }
            cel(&s)
        })
        .collect();
    if l.ocultos_na_celula.0 > 0 {
        partes.push(format!(
            "+{} valor(es) só em perfis ({} perfis)",
            l.ocultos_na_celula.0, l.ocultos_na_celula.1
        ));
    }
    if partes.is_empty() {
        "—".into()
    } else {
        partes.join("<br>")
    }
}

fn render_linha(l: &Linha, anterior: Option<&(String, String, String)>) -> String {
    let padrao = match &l.padrao {
        Some(p) => format!("{p} ({})", l.padrao_fonte),
        None => "desconhecido".into(),
    };
    let padrao = match &l.base_atual {
        Some(b) => format!("{padrao}; base hoje {b}"),
        None => padrao,
    };
    let (des, refe) = match anterior {
        Some((d, r, _)) => (cel_crua(d), cel_crua(r)),
        None => (cel(&l.desfecho), cel(&l.referencia)),
    };
    format!(
        "| `0x{:08X}` | {} | {} | {} | {} | {} | {} | {} |",
        l.id,
        if l.nome.is_empty() {
            "—".into()
        } else {
            cel(&l.nome)
        },
        cel(&l.fontes),
        cel(&l.prova),
        cel(&padrao),
        celula_valores(l),
        des,
        refe
    )
}

/// Contexto do cabeçalho.
struct Cabecalho<'a> {
    data: String,
    comando: String,
    citacoes: Vec<String>,
    /// FrameTune instalado, ambiente do medidor e candidato ligado no momento da leitura.
    estado: String,
    driver: &'a Driver,
}

/// O que podia ter gravado no perfil base antes da leitura (só lê; não recusa, porque o
/// inventário não mede: o estado fica no cabeçalho para ler a coluna "base hoje").
fn estado_na_leitura() -> String {
    let ft = match nvt_ambiente::conferir_frametune() {
        Ok(_) => "FrameTune instalado desligado e fechado".to_string(),
        Err(e) => format!("FrameTune instalado: {e}"),
    };
    let amb = match nvt_ambiente::pendente(&crate::ambiente::pasta_ambiente()) {
        Ok(None) => "ambiente do medidor: nada aplicado".to_string(),
        Ok(Some(p)) => format!("ambiente do medidor: {p}"),
        Err(e) => format!("ambiente do medidor: não lido ({e})"),
    };
    let cand = match candidatos::estado(Path::new(crate::PASTA)) {
        Ok(None) => "nenhum candidato ligado".to_string(),
        Ok(Some(c)) => format!("candidato ligado: {c}"),
        Err(e) => format!("candidato: não lido ({e})"),
    };
    format!("{ft}; {amb}; {cand}")
}

fn contar<'a>(it: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for s in it {
        *m.entry(s.to_string()).or_insert(0) += 1;
    }
    m
}

fn render(
    e: &Entradas,
    linhas: &[Linha],
    cab: &Cabecalho<'_>,
    anteriores_: &BTreeMap<u32, (String, String, String)>,
) -> String {
    let d = cab.driver;
    let mut o = String::new();
    let w = &mut o;
    let listas = e.ids_listas();
    let tam = |s: &Result<BTreeSet<u32>, String>| {
        s.as_ref()
            .map_or_else(|er| format!("indisponível ({er})"), |x| x.len().to_string())
    };
    let ocultas: Vec<&Linha> = linhas.iter().filter(|l| l.oculta).collect();
    let ocultas_fora = ocultas.iter().filter(|l| !listas.contains(&l.id)).count();
    let existentes = linhas.iter().filter(|l| l.existe).count();
    let n_pred = d.perfis.iter().filter(|p| p.predefinido).count();
    let jogos_achados: BTreeSet<&str> = d
        .perfis
        .iter()
        .filter(|p| p.predefinido)
        .filter_map(|p| p.jogo.map(|j| d.jogos[j].as_str()))
        .collect();
    let ids_perfis = d
        .usos
        .keys()
        .filter(|&&id| d.usos_predefinidos(id).next().is_some())
        .count();
    let ids_so_perfis = d
        .usos
        .keys()
        .filter(|&&id| {
            d.usos_predefinidos(id).next().is_some()
                && !d.em(&d.ids_interna, id)
                && !d.em(&d.ids_publica, id)
        })
        .count();
    let ref_sem_prova = e.referencia.as_ref().map_or(0, |r| {
        r.entradas
            .keys()
            .filter(|id| !listas.contains(id) && d.provas(**id).is_empty())
            .count()
    });
    let valores_ok = d
        .respostas
        .iter()
        .filter(|(id, r)| !CONTROLES.contains(id) && matches!(r, Resposta::Valores { .. }))
        .count();

    let _ = writeln!(
        w,
        "# Varredura do NVIDIA Profile Inspector (inventário E0 e triagem E1)\n"
    );
    let _ = writeln!(
        w,
        "Registro da fase E (PRD `maximizar-experiencia-jogo` §7.E): uma linha por ID de \
         setting do driver, com o desfecho. Gerado por `nvt-medir inventario`, que **só lê** \
         o driver (NVAPI) e as fontes; não grava no driver nem no registro do Windows.\n"
    );
    let _ = writeln!(w, "- Data (UTC): {}", cab.data);
    let _ = writeln!(w, "- Comando: `{}`", cab.comando);
    let _ = writeln!(w, "- Driver: {}; GPU: {}", d.versao, d.gpu);
    let _ = writeln!(
        w,
        "- Perfil base do driver: “{}”; estado na leitura: {}\n",
        cel(&d.nome_base),
        cel(&cab.estado)
    );

    let _ = writeln!(w, "## Fontes\n");
    let _ = writeln!(w, "| Fonte | Arquivo | URL | Commit | sha-256 |");
    let _ = writeln!(w, "|---|---|---|---|---|");
    for c in &cab.citacoes {
        let _ = writeln!(w, "{c}");
    }
    let _ = writeln!(
        w,
        "\nIDs de interface da NVAPI: `NvAPI_DRS_EnumAvailableSettingIds` = `0xF020614A` e \
         `NvAPI_DRS_EnumAvailableSettingValues` = `0x2EC39F90` em `nvapi_interface.h` \
         (NVIDIA/nvapi `51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e`, linhas 534–535); a entrada \
         interna da enumeração de IDs, `0xE5DE48E5`, é a do NPI 3.0.2.3 (`NvapiDrsWrapper.cs`, \
         `2994194abe61f6807a3ea2015cdd875f6e1fc67b`). Perfis de jogos = perfis predefinidos \
         com o exe de um jogo de `{JOGOS_TOML}`.\n"
    );
    let _ = writeln!(
        w,
        "**Política de fonte** (decisão do líder na triagem E1, 2026-12-04): valor **nomeado** \
         do `Reference.xml` (com nome ou semântica; fonte `ref` acima, com commit e sha-256) \
         conta como fonte identificável citada, como manda a spec (decisão 2: \"valor de fonte \
         identificável citada\"). A restrição do PRD §7.E0 (\"`Reference.xml` só para nomes\") \
         era mais estrita que a spec e deixou de valer. Valor do `Reference.xml` cujo nome é só \
         o número (`0x00000001`, `5`, `Value 0x00000004`, `50 [Default]`) não conta; o padrão \
         que o `Reference.xml` anuncia (`[Default]`, `OverrideDefault`) não substitui o do \
         driver, mas fica no nome do valor.\n"
    );

    let _ = writeln!(w, "## Contagens\n");
    let _ = writeln!(w, "| Conjunto | IDs |");
    let _ = writeln!(w, "|---|---|");
    for l in &e.listas {
        let com_valores = l
            .entradas
            .values()
            .filter(|x| !x.valores.is_empty())
            .count();
        let _ = writeln!(
            w,
            "| `{}` | {} ({} com valores) |",
            l.rotulo,
            l.entradas.len(),
            com_valores
        );
    }
    let _ = writeln!(
        w,
        "| União das listas (`.h` ∪ `CustomSettingNames.xml`) | {} |",
        listas.len()
    );
    if let Some(r) = &e.referencia {
        let _ = writeln!(
            w,
            "| `ref` (`Reference.xml`: nomes e valores nomeados) | {} ({} fora das listas sem prova no driver: fora do universo) |",
            r.entradas.len(),
            ref_sem_prova
        );
    }
    let _ = writeln!(
        w,
        "| Driver: `EnumAvailableSettingIds` interna | {} |",
        tam(&d.ids_interna)
    );
    let _ = writeln!(
        w,
        "| Driver: `EnumAvailableSettingIds` pública | {} |",
        tam(&d.ids_publica)
    );
    let _ = writeln!(
        w,
        "| Driver: `EnumAvailableSettingValues` respondeu (padrão e valores) | {valores_ok} |"
    );
    let _ = writeln!(
        w,
        "| Driver: perfis varridos / predefinidos / de jogos competitivos | {} / {} / {} ({} de {} jogos: {}) |",
        d.perfis.len(),
        n_pred,
        d.perfis
            .iter()
            .filter(|p| p.predefinido && p.jogo.is_some())
            .count(),
        jogos_achados.len(),
        d.jogos.len(),
        cel(&jogos_achados.iter().copied().collect::<Vec<_>>().join(", "))
    );
    let _ = writeln!(
        w,
        "| Driver: IDs com valor predefinido em perfil predefinido (só nos perfis: {ids_so_perfis}) | {ids_perfis} |"
    );
    let _ = writeln!(
        w,
        "| **Linhas do registro (universo)** | **{}** |",
        linhas.len()
    );
    let _ = writeln!(
        w,
        "| Ocultas (fora das listas: {ocultas_fora}; das listas recusadas pela pública: {}) | {} |",
        ocultas.len() - ocultas_fora,
        ocultas.len()
    );
    let _ = writeln!(w, "| Existentes no driver (alguma prova) | {existentes} |");
    let mantidas = anteriores_
        .keys()
        .filter(|id| !linhas.iter().any(|l| l.id == **id))
        .count();
    if mantidas > 0 {
        let _ = writeln!(
            w,
            "| Linhas mantidas do registro anterior fora do universo atual | {mantidas} |"
        );
    }

    let desfechos: Vec<String> = linhas
        .iter()
        .map(|l| match anteriores_.get(&l.id) {
            Some((d_, _, _)) => d_.clone(),
            None => l.desfecho.clone(),
        })
        .collect();
    let por = contar(desfechos.iter().map(|s| {
        // Agrupa "triagem: candidata (lote N, …)" por lote.
        s.split(" — ").next().unwrap_or(s)
    }));
    let _ = writeln!(w, "\n### Por desfecho\n");
    let _ = writeln!(w, "| Desfecho | Linhas |");
    let _ = writeln!(w, "|---|---|");
    for (k, n) in &por {
        let _ = writeln!(w, "| {} | {n} |", cel_crua(k));
    }

    let candidatas: Vec<&Linha> = linhas
        .iter()
        .zip(&desfechos)
        .filter(|(_, d_)| {
            d_.starts_with("triagem: candidata") || d_.starts_with("triagem: sem pré-triagem")
        })
        .map(|(l, _)| l)
        .collect();
    let provaveis: Vec<&Linha> = linhas
        .iter()
        .zip(&desfechos)
        .filter(|(_, d_)| d_.starts_with("triagem: provável"))
        .map(|(l, _)| l)
        .collect();
    let soma = |v: &[&Linha], f: fn(&Linha) -> usize| v.iter().map(|l| f(l)).sum::<usize>();
    let _ = writeln!(w, "\n### Pares (ID, valor) para a triagem E1\n");
    let _ = writeln!(
        w,
        "Valor citado por fonte, diferente do padrão do driver e do valor do perfil base hoje \
         (padrão desconhecido não exclui nada); \"até {VALORES_POR_ID}\" aplica o teto do §7.E \
         priorizando o valor mais usado em perfis de jogos e depois em perfis predefinidos.\n"
    );
    let _ = writeln!(
        w,
        "| Linhas | IDs | Pares (todos) | Pares (até {VALORES_POR_ID} por ID) |"
    );
    let _ = writeln!(w, "|---|---|---|---|");
    let _ = writeln!(
        w,
        "| Candidatas (sem filtro provável) | {} | {} | {} |",
        candidatas.len(),
        soma(&candidatas, |l| l.pares),
        soma(&candidatas, |l| l.pares_prioritarios)
    );
    let _ = writeln!(
        w,
        "| Com filtro provável F2–F9 (a confirmar) | {} | {} | {} |",
        provaveis.len(),
        soma(&provaveis, |l| l.pares),
        soma(&provaveis, |l| l.pares_prioritarios)
    );
    let pendentes = desfechos
        .iter()
        .filter(|d_| d_.starts_with("pendente"))
        .count();
    // Candidato DRS pendente = todo ID dele `pendente` no registro, no lote dele.
    let desfecho_de: BTreeMap<u32, &str> = linhas
        .iter()
        .zip(&desfechos)
        .map(|(l, d_)| (l.id, d_.as_str()))
        .collect();
    let pendente_em = |c: &candidatos::Candidato, lote: &str| {
        let s = c.settings_drs();
        !s.is_empty()
            && s.iter().all(|(id, _, _)| {
                desfecho_de
                    .get(id)
                    .is_some_and(|d_| varredura::lotes_pendentes(d_).iter().any(|x| x == lote))
            })
    };
    let mut pares_pendentes: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut candidatos_pendentes = 0usize;
    for l in varredura::LOTES {
        for c in l.candidatos.iter().filter(|c| pendente_em(c, l.nome)) {
            candidatos_pendentes += 1;
            pares_pendentes.extend(
                c.settings_drs()
                    .into_iter()
                    .filter_map(|(id, v, _)| v.map(|v| (id, v))),
            );
        }
    }
    let n_pares = pares_pendentes.len();
    let _ = writeln!(
        w,
        "| Pendentes (`pendente (lote …)`; pares distintos dos {candidatos_pendentes} candidatos pendentes nos lotes de `{VARREDURA_RS}`) | {pendentes} | {n_pares} | {n_pares} |"
    );

    let _ = writeln!(w, "\n### Lotes (E2)\n");
    let _ = writeln!(
        w,
        "Até {MAXIMO_POR_LOTE} candidatos por lote, um valor por candidato, na ordem do §7.E2; rodam pelo \
         nome (`nvt-medir checar lote-N --sim bevy`, `nvt-medir auto lote-N --sim bevy`; também \
         `lote-r`) e ficam fora do `auto` padrão. Nome dos candidatos DRS: `drs-<id>-<valor>` \
         (`-jogo` no perfil de teste); o candidato combinado (chave e parâmetro gravados juntos) \
         é `drs-<id1>-<id2>`. Lote medido fica na lista (os nomes valem para o `decidir`); a \
         situação de cada candidato vem do desfecho no registro.\n"
    );
    let _ = writeln!(w, "| Lote | Tema | Situação | Candidatos |");
    let _ = writeln!(w, "|---|---|---|---|");
    for l in varredura::LOTES {
        let nomes: Vec<String> = l
            .candidatos
            .iter()
            .map(|c| format!("`{}`", c.nome))
            .collect();
        let drs = l
            .candidatos
            .iter()
            .filter(|c| !c.settings_drs().is_empty())
            .count();
        let n = l
            .candidatos
            .iter()
            .filter(|c| pendente_em(c, l.nome))
            .count();
        let situacao = if l.medido {
            "medido".to_string()
        } else if drs == 0 {
            "pendente (Windows: `regras/varredura-windows.md`)".to_string()
        } else if n == l.candidatos.len() {
            "pendente".to_string()
        } else {
            format!("pendente: {n} de {}", l.candidatos.len())
        };
        let _ = writeln!(
            w,
            "| `{}` | {} | {situacao} | {} |",
            l.nome,
            cel(l.tema),
            nomes.join(", ")
        );
    }

    let _ = writeln!(w, "\n## Filtros e regras mecânicas\n");
    let _ = writeln!(
        w,
        "Ordem do §7.E (E1); o descarte cita o filtro, e a referência começa com `mecânico:` \
         quando foi automático.\n"
    );
    let _ = writeln!(
        w,
        "- **Provas de existência** (coluna \"No driver\"): `enum interna`/`enum pública` \
         (`EnumAvailableSettingIds`), `valores (n)` (`EnumAvailableSettingValues` respondeu), \
         `nome` (`GetSettingNameFromId`), `perfis predefinidos n` (valor predefinido pela NVIDIA \
         num perfil predefinido; valor só do usuário não prova). Controle negativo: {}.",
        d.controles
            .iter()
            .map(|(c, p)| if p.is_empty() {
                format!("`0x{c:08X}` sem prova")
            } else {
                format!("`0x{c:08X}` respondeu ({})", p.join(", "))
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        w,
        "- **Oculta**: existe no driver e está fora das listas, ou está nas listas e a NVAPI \
         pública a recusa (fora da enumeração pública e -160 em `EnumAvailableSettingValues`). \
         Tratada como documentada."
    );
    let _ = writeln!(
        w,
        "- **Padrão**: o de `EnumAvailableSettingValues` (`drv`); sem ele, o valor predefinido do \
         perfil base; senão, desconhecido. \"base hoje\" = valor gravado no perfil base agora, \
         quando difere do padrão."
    );
    let _ = writeln!(
        w,
        "- **Valores citáveis**: enum do `.h` (`h`), valores do `CustomSettingNames.xml` \
         (`csn-…`), `EnumAvailableSettingValues` (`drv`), valores predefinidos em perfis \
         predefinidos (`perfis n`, `jogos n`) e, pela política de fonte, valores nomeados do \
         `Reference.xml` (`ref`); nome do valor pela fonte ou pelo `Reference.xml`. Até \
         {VALORES_DE_PERFIL_EXIBIDOS} valores só de perfis por linha; o resto fica resumido."
    );
    let _ = writeln!(
        w,
        "- **F0** (trava, mecânico): nenhuma prova → `descartada: F0`.\n\
         - **F1** (trava, mecânico): existe, mas nenhum valor citável (nem valor nomeado do \
         `Reference.xml`) → `descartada: F1`.\n\
         - **F2–F9**: da pré-triagem (`pretriagem.csv`, só fontes) como `triagem: provável Fn`, \
         confirmadas ou corrigidas na triagem manual (E1). F3 não descarta nada: o AtlasOS não \
         aplica setting do driver (`local/inspector/atlas-nvidia.md`). F7 não descarta: medir só \
         por jogo (perfil de teste, cenário `jogo`, lote próprio).\n\
         - **F10** (mecânico): setting gravada por regra ativa (`{BASE_TOML}` + `{CATALOGO_TOML}`) \
         ou candidato medido em seção do \"{CICLO}\" de `{CANDIDATOS_DRS}` → `já medida`.\n\
         - **F11**: candidato arquivado em `candidatos.rs` (anterior ao ciclo) não conta como \
         medido: só nota na referência; a linha volta a lote se passar F0–F9 (e F12–F13).\n\
         - **F12 — sem mecanismo plausível** sobre frametime, latência ou FPS em D3D11/D3D12/Vulkan \
         nos simuladores (identificação de app, telemetria, Optimus/notebook, HDR/cor, áudio, \
         overlays, flags de correção visual, recurso que a base já fixa ou que os simuladores não \
         usam) → `descartada: F12`, só com justificativa concreta na referência; na dúvida, a \
         linha **não** é descartada.\n\
         - **F13 — correção de compatibilidade específica de aplicativo**: o valor é correção \
         pontual (contorna defeito de um motor ou app, sem efeito de desempenho esperado em \
         outros) e aplicá-lo no global só arrisca a compatibilidade (restrição dura) → \
         `descartada: F13`, com a evidência (valor, contagem e perfis, lidos por `nvt-medir \
         inventario … --usos <arq.csv>`). O que sustenta o F13 é a **evidência de correção \
         pontual**, não a contagem: o risco de compatibilidade no global vale para qualquer \
         oculta, e a spec autoriza promover ocultas. Sinais de correção pontual: setting com \
         nome de contorno (WAR, hack, validação, emulação, desligar recurso) com o valor em \
         perfis de um título ou motor; valor só em apps que não são jogos ou em benchmarks. O \
         corte \"oculta sem nome nem semântica com todo valor em até 3 perfis predefinidos\" é \
         **heurística declarada** da E1 (arbitrária: as ocultas sem nome dos lotes em mais \
         perfis carregam o mesmo risco); para cada oculta promovida, registrar o risco residual \
         e exigir que ela sobreviva à validação cumulativa (fase F) nas duas APIs. Jogo \
         competitivo que já tem o valor no próprio perfil não ganha nada com uma regra por jogo; \
         no global, só o risco. Exceção registrada: `0x00C63A79 = 2` (High Command Queue, só no \
         perfil RemoteFX) ficou no lote 1 apesar do F13 de apps que não são jogos (mecanismo de \
         fila direto, custo baixo; auditoria, achado 7).\n\
         - **E1** (`E1: …` na referência): toda linha `triagem: …` vira `descartada: F<n>`, \
         `já medida` ou `pendente (lote …)` (`pendente (lotes 5 e 8)` quando dois lotes têm \
         candidato do ID). Ocultas são tratadas como as documentadas. Valores por ID: só os \
         citados por fonte, fora do padrão do driver e da base, no máximo {VALORES_POR_ID} \
         (contando os já medidos), priorizando o mais usado em perfis de jogos e o que a fonte \
         associa a desempenho ou latência; energia/clock só na forma por jogo (F7). A auditoria \
         independente da triagem (`local/varredura/auditoria-e1.md`) corrigiu desfechos sem \
         medir (`E1 (auditoria, achado n)` na referência) e abriu o `lote-8`.\n\
         - **E2** (medição): `medida: <decisão> — <execuções; decidir>`, com a decisão do \
         `decidir` (`Descartar` = fora: piora; `SemEfeito` = fora: sem ganho medido; \
         `Consultar` e o que o líder decidiu). Quando outro valor do mesmo ID ainda está num \
         lote, o desfecho fica `pendente (lote …)` e a referência guarda o que já foi medido \
         (`E2 (lote n): <candidato> …`). Execuções e Δ em `local/varredura/lotes.md`.\n\
         - Linhas sem filtro: `triagem: candidata (lote sugerido, interesse)` da pré-triagem, ou \
         `triagem: sem pré-triagem` (ID só do driver).\n\
         - **Mescla ao regerar**: linhas com desfecho `triagem: …` ou referência `mecânico: …` \
         são recalculadas; qualquer outro desfecho (escrito na triagem ou na medição) é \
         preservado com a referência, por ID. No fim da fase E nenhuma linha fica em `triagem:` \
         nem `pendente`."
    );
    // Revisão das F1 pela política de fonte (referência `E1 (revisão da fonte): …`).
    let revistas: Vec<&str> = linhas
        .iter()
        .zip(&desfechos)
        .filter(|(l, _)| {
            anteriores_
                .get(&l.id)
                .is_some_and(|(_, r, _)| r.starts_with(REVISAO_FONTE))
        })
        .map(|(_, d_)| d_.split(" — ").next().unwrap_or(d_))
        .collect();
    let f1 = desfechos
        .iter()
        .filter(|d_| *d_ == "descartada: F1")
        .count();
    let por_rev: Vec<String> = contar(revistas.iter().copied())
        .iter()
        .map(|(k, n)| format!("{} {n}", cel_crua(k)))
        .collect();
    let _ = writeln!(
        w,
        "- **Revisão das F1 pela política de fonte** (E1, 2026-12-04): toda linha `descartada: F1` \
         foi revista com a regra nova. As que passaram a ter valor nomeado citável no \
         `Reference.xml` saíram do F1 mecânico e passaram de novo por F2–F13, com a referência \
         `{REVISAO_FONTE}: …` ({}{}); as que seguem sem valor nomeado ficam `descartada: F1` \
         ({f1}, com o motivo na referência).",
        revistas.len(),
        if por_rev.is_empty() {
            String::new()
        } else {
            format!(": {}", por_rev.join("; "))
        }
    );

    let _ = writeln!(w, "\n## Registro\n");
    let _ = writeln!(
        w,
        "| ID | Nome | Fontes | No driver (prova) | Padrão | Valores citáveis (fonte) | Desfecho | Referência |"
    );
    let _ = writeln!(w, "|---|---|---|---|---|---|---|---|");
    let mut ids: BTreeSet<u32> = linhas.iter().map(|l| l.id).collect();
    ids.extend(anteriores_.keys());
    for id in ids {
        match linhas.iter().find(|l| l.id == id) {
            Some(l) => {
                let _ = writeln!(w, "{}", render_linha(l, anteriores_.get(&id)));
            }
            None => {
                if let Some((_, _, linha)) = anteriores_.get(&id) {
                    let _ = writeln!(w, "{linha}");
                }
            }
        }
    }
    o
}

// ───────────────────────────────────────────────────────────────── usos (evidência do F13)

/// Campo de CSV entre aspas (aspas internas dobradas).
fn campo_csv(s: &str) -> String {
    format!("\"{}\"", limpa(s).replace('"', "\"\""))
}

/// `--usos`: por ID e valor **predefinido pela NVIDIA**, os perfis predefinidos que o usam
/// (contagem, jogos competitivos e nomes dos perfis). É a evidência do F13 (correção de
/// compatibilidade de poucos jogos) na triagem E1; o registro não muda.
fn usos_csv(d: &Driver) -> String {
    let mut o = String::from(
        "id,valor,perfis,jogos,nomes
",
    );
    for &id in d.usos.keys() {
        let mut por: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (u, v) in d.usos_predefinidos(id) {
            por.entry(v.to_string()).or_default().push(u.perfil);
        }
        for (v, ps) in por {
            let jogos: BTreeSet<&str> = ps
                .iter()
                .filter_map(|&p| d.perfis[p].jogo.map(|j| d.jogos[j].as_str()))
                .collect();
            let mut nomes: Vec<&str> = ps.iter().map(|&p| d.perfis[p].nome.as_str()).collect();
            nomes.sort_unstable();
            let _ = writeln!(
                o,
                "0x{id:08X},{},{},{},{}",
                campo_csv(&v),
                ps.len(),
                campo_csv(&jogos.into_iter().collect::<Vec<_>>().join("; ")),
                campo_csv(&nomes.join("; "))
            );
        }
    }
    o
}

// ───────────────────────────────────────────────────────────────── comando

fn opcoes(args: &[String], nome: &str) -> Vec<String> {
    args.iter()
        .enumerate()
        .filter(|(_, a)| *a == nome)
        .filter_map(|(i, _)| args.get(i + 1).cloned())
        .collect()
}

fn ler_texto(p: &Path) -> Result<(String, String), String> {
    let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let sha = sha256_hex(&bytes);
    let texto = String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .to_string();
    Ok((texto, sha))
}

fn rotulo_csn(p: &Path, usados: &[String]) -> String {
    let pasta = p
        .parent()
        .and_then(|x| x.file_name())
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let versao = pasta.strip_prefix("npi-").unwrap_or(&pasta);
    let mut r = if versao.is_empty() {
        "csn".to_string()
    } else {
        format!("csn-{versao}")
    };
    let mut n = 2;
    while usados.contains(&r) {
        r = format!("csn-{versao}-{n}");
        n += 1;
    }
    r
}

/// `nvt-medir inventario …`.
pub fn comando(args: &[String]) -> Result<(), String> {
    let h = opcao(args, "--h").ok_or("falta --h <NvApiDriverSettings.h>")?;
    let csns = opcoes(args, "--csn");
    if csns.is_empty() {
        return Err("falta --csn <CustomSettingNames.xml> (repita para cada versão)".into());
    }
    let refe = opcao(args, "--ref");
    let saida = PathBuf::from(opcao(args, "--saida").unwrap_or_else(|| SAIDA_PADRAO.into()));
    let fontes_md = opcao(args, "--fontes").unwrap_or_else(|| FONTES_PADRAO.into());
    let pre_csv = opcao(args, "--pretriagem").unwrap_or_else(|| PRETRIAGEM_PADRAO.into());

    let citadas = match std::fs::read_to_string(&fontes_md) {
        Ok(t) => ler_fontes_md(&t),
        Err(e) => {
            eprintln!("aviso: {fontes_md}: {e} (cabeçalho sem URL e commit)");
            Vec::new()
        }
    };
    let mut citacoes = Vec::new();
    let mut confere = |rotulo: &str, p: &Path, sha: &str| -> Result<(), String> {
        let c = citacao_de(&citadas, p);
        if let Some(c) = c {
            if c.sha256 != sha {
                return Err(format!(
                    "{}: sha-256 {sha} difere do citado em {fontes_md} ({})",
                    p.display(),
                    c.sha256
                ));
            }
        }
        citacoes.push(format!(
            "| `{rotulo}` | `{}` | {} | {} | `{sha}` |",
            cel(&p.to_string_lossy().replace('\\', "/")),
            c.map_or("—".into(), |c| cel(&c.url)),
            c.map_or("—".into(), |c| {
                commit_da_url(&c.url)
                    .map_or_else(|| cel(&c.origem), |x| format!("`{x}` — {}", cel(&c.origem)))
            }),
        ));
        Ok(())
    };

    let mut e = Entradas::default();
    let (texto, sha) = ler_texto(Path::new(&h))?;
    confere("h", Path::new(&h), &sha)?;
    e.listas.push(Lista {
        rotulo: "h".into(),
        entradas: ler_h(&texto).map_err(|er| format!("{h}: {er}"))?,
    });
    let mut usados = vec!["h".to_string()];
    for c in &csns {
        let p = Path::new(c);
        let (texto, sha) = ler_texto(p)?;
        let rotulo = rotulo_csn(p, &usados);
        confere(&rotulo, p, &sha)?;
        usados.push(rotulo.clone());
        e.listas.push(Lista {
            rotulo,
            entradas: ler_xml(&texto).map_err(|er| format!("{c}: {er}"))?,
        });
    }
    if let Some(r) = &refe {
        let p = Path::new(r);
        let (texto, sha) = ler_texto(p)?;
        confere("ref", p, &sha)?;
        e.referencia = Some(Lista {
            rotulo: "ref".into(),
            entradas: ler_xml(&texto).map_err(|er| format!("{r}: {er}"))?,
        });
    }
    match std::fs::read_to_string(&pre_csv) {
        Ok(t) => e.pre = ler_pretriagem(&t).map_err(|er| format!("{pre_csv}: {er}"))?,
        Err(er) => eprintln!("aviso: {pre_csv}: {er} (F2–F9 sem pré-triagem)"),
    }
    let ler = |p: &str| std::fs::read_to_string(p).map_err(|er| format!("{p}: {er}"));
    e.medidos = medidos(
        &ler(BASE_TOML)?,
        &ler(CATALOGO_TOML)?,
        &ler(CANDIDATOS_DRS)?,
    )?;
    let jogos = ler_jogos(&ler(JOGOS_TOML)?)?;

    let mut candidatos_ids = e.ids_listas();
    if let Some(r) = &e.referencia {
        candidatos_ids.extend(r.entradas.keys());
    }
    println!("lendo o driver (só leitura)…");
    let d = ler_driver(&candidatos_ids, &jogos)?;
    if let Some((c, p)) = d.controles.iter().find(|(_, p)| !p.is_empty()) {
        return Err(format!(
            "controle negativo 0x{c:08X} respondeu ({}): as provas não são confiáveis",
            p.join(", ")
        ));
    }
    if let Some(arq) = opcao(args, "--usos") {
        // Só a evidência dos perfis: o registro não é regerado.
        std::fs::write(&arq, usos_csv(&d)).map_err(|er| format!("{arq}: {er}"))?;
        println!("{arq}: usos predefinidos de {} IDs", d.usos.len());
        return Ok(());
    }
    let linhas = montar(&e, &d);
    let anteriores_ = match std::fs::read_to_string(&saida) {
        Ok(t) => anteriores(&t),
        Err(_) => BTreeMap::new(),
    };
    let data = crate::auto::carimbo();
    let estado = estado_na_leitura();
    let cab = Cabecalho {
        data: format!(
            "{}-{}-{} {}:{}:{}",
            &data[0..4],
            &data[4..6],
            &data[6..8],
            &data[9..11],
            &data[11..13],
            &data[13..15]
        ),
        comando: format!("nvt-medir inventario {}", args.join(" ")),
        citacoes,
        estado,
        driver: &d,
    };
    let texto = render(&e, &linhas, &cab, &anteriores_);
    if let Some(pai) = saida.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pai).map_err(|er| format!("{}: {er}", pai.display()))?;
    }
    std::fs::write(&saida, texto).map_err(|er| format!("{}: {er}", saida.display()))?;
    let ocultas = linhas.iter().filter(|l| l.oculta).count();
    println!(
        "{}: {} linhas ({} ocultas, {} existentes no driver, {} desfechos preservados)",
        saida.display(),
        linhas.len(),
        ocultas,
        linhas.iter().filter(|l| l.existe).count(),
        anteriores_.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests;

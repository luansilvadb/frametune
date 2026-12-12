//! Steam: `appcache\appinfo.vdf` (binário) → exe de lançamento sugerido.
//!
//! O arquivo guarda os metadados de cada app que o cliente conhece, inclusive
//! `config/launch/<n>/executable`. Esse exe é o que a Steam executa, que pode
//! ser um bootstrap ou launcher do jogo: por isso vira só sugestão
//! ([`DetectedGame::exe_sugerido`]), nunca exe indicado.
//!
//! Formato (versões 27, 28 e 29): cabeçalho `magic u32`, `universo u32` e, na
//! 29, `offset i64` da tabela de nomes de chave. Depois, por app: `appid u32`
//! (0 encerra), `tamanho u32`, campos fixos e um KeyValues binário. Na 29 as
//! chaves são índices `u32` da tabela; antes, texto terminado em zero.
//!
//! [`DetectedGame::exe_sugerido`]: crate::deteccao::DetectedGame::exe_sugerido

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::deteccao::vdf::Vdf;

const MAGIC_27: u32 = 0x0756_4427;
const MAGIC_28: u32 = 0x0756_4428;
const MAGIC_29: u32 = 0x0756_4429;

/// Maior `appinfo.vdf` lido; acima disso, sem sugestões.
pub const LIMITE_LEITURA: u64 = 512 * 1024 * 1024;

/// Profundidade máxima do KeyValues de um app.
const PROFUNDIDADE_MAX: usize = 32;

/// Leitor com verificação de limites.
struct Cursor<'a> {
    dados: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let fim = self.pos.checked_add(n).filter(|f| *f <= self.dados.len());
        let fim = fim.ok_or("appinfo.vdf truncado")?;
        let b = &self.dados[self.pos..fim];
        self.pos = fim;
        Ok(b)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }

    fn texto(&mut self) -> Result<String, String> {
        let resto = &self.dados[self.pos.min(self.dados.len())..];
        let n = resto
            .iter()
            .position(|b| *b == 0)
            .ok_or("texto sem terminador")?;
        let s = String::from_utf8_lossy(&resto[..n]).into_owned();
        self.pos += n + 1;
        Ok(s)
    }

    fn texto_largo(&mut self) -> Result<String, String> {
        let mut u = Vec::new();
        loop {
            let c = u16::from_le_bytes(self.bytes(2)?.try_into().unwrap());
            if c == 0 {
                return Ok(String::from_utf16_lossy(&u));
            }
            u.push(c);
        }
    }
}

/// KeyValues binário até o fim do objeto (`0x08`).
fn objeto(c: &mut Cursor, nomes: Option<&[String]>, prof: usize) -> Result<Vdf, String> {
    if prof > PROFUNDIDADE_MAX {
        return Err("KeyValues fundo demais".into());
    }
    let mut itens = Vec::new();
    loop {
        let tipo = c.u8()?;
        if tipo == 0x08 || tipo == 0x0B {
            return Ok(Vdf::Objeto(itens));
        }
        let chave = match nomes {
            Some(n) => {
                let i = c.u32()? as usize;
                n.get(i).cloned().ok_or("índice de chave inválido")?
            }
            None => c.texto()?,
        };
        let valor = match tipo {
            0x00 => objeto(c, nomes, prof + 1)?,
            0x01 => Vdf::Texto(c.texto()?),
            0x02 => Vdf::Texto((c.u32()? as i32).to_string()),
            0x03 => Vdf::Texto(f32::from_bits(c.u32()?).to_string()),
            0x04 | 0x06 => Vdf::Texto(c.u32()?.to_string()),
            0x05 => Vdf::Texto(c.texto_largo()?),
            0x07 => Vdf::Texto(c.u64()?.to_string()),
            0x0A => Vdf::Texto((c.u64()? as i64).to_string()),
            t => return Err(format!("tipo de KeyValues desconhecido: {t:#04x}")),
        };
        itens.push((chave, valor));
    }
}

/// Metadados dos apps de `appids` (os demais são pulados sem decodificar).
pub fn apps(dados: &[u8], appids: &HashSet<u32>) -> Result<HashMap<u32, Vdf>, String> {
    let mut c = Cursor { dados, pos: 0 };
    let magic = c.u32()?;
    if !matches!(magic, MAGIC_27 | MAGIC_28 | MAGIC_29) {
        return Err(format!(
            "versão de appinfo.vdf não suportada: {magic:#010x}"
        ));
    }
    c.u32()?; // universo
    let nomes = if magic == MAGIC_29 {
        let offset = usize::try_from(c.u64()?).map_err(|_| "offset inválido")?;
        let mut t = Cursor { dados, pos: offset };
        let n = t.u32()? as usize;
        // Cada nome ocupa ao menos um byte: limita a reserva a dados reais.
        let mut v = Vec::with_capacity(n.min(dados.len()));
        for _ in 0..n {
            v.push(t.texto()?);
        }
        Some(v)
    } else {
        None
    };
    // estado, atualização, token, sha1 e mudança; sha1 binário a partir da 28.
    let fixos = 4 + 4 + 8 + 20 + 4 + if magic == MAGIC_27 { 0 } else { 20 };
    let mut out = HashMap::new();
    loop {
        let appid = c.u32()?;
        if appid == 0 {
            break;
        }
        let tamanho = c.u32()? as usize;
        let fim = c.pos.checked_add(tamanho).filter(|f| *f <= dados.len());
        let fim = fim.ok_or("app truncado")?;
        if appids.contains(&appid) && tamanho >= fixos {
            let mut app = Cursor {
                dados: &dados[..fim],
                pos: c.pos + fixos,
            };
            // Um app ilegível não derruba os outros.
            if let Ok(v) = objeto(&mut app, nomes.as_deref(), 0) {
                out.insert(appid, v);
            }
        }
        c.pos = fim;
    }
    Ok(out)
}

/// Tipos de lançamento que não abrem o jogo.
const TIPOS_FORA: &[&str] = &[
    "server",
    "editor",
    "manual",
    "benchmark",
    "safemode",
    "vr",
    "config",
    "tool",
];

/// Exes de lançamento para Windows, os de tipo `default` primeiro, sem os de
/// beta, de outro sistema ou que não abrem o jogo. Relativos à instalação.
pub fn exes_de_lancamento(app: &Vdf) -> Vec<String> {
    let Some(launch) = (app.get("appinfo").or(Some(app)))
        .and_then(|a| a.get("config"))
        .and_then(|c| c.get("launch"))
    else {
        return Vec::new();
    };
    let mut v: Vec<(bool, u32, String)> = Vec::new();
    for (k, l) in launch.itens() {
        let Some(exe) = l.get_texto("executable").map(str::trim) else {
            continue;
        };
        if !exe.to_lowercase().ends_with(".exe") || exe.contains("://") {
            continue;
        }
        let cfg = l.get("config");
        let os_ok = (cfg.and_then(|c| c.get_texto("oslist")))
            .is_none_or(|os| os.is_empty() || os.to_lowercase().contains("windows"));
        let beta = cfg.and_then(|c| c.get_texto("BetaKey")).is_some();
        let tipo = l.get_texto("type").unwrap_or("").to_lowercase();
        if !os_ok || beta || TIPOS_FORA.contains(&tipo.as_str()) {
            continue;
        }
        let padrao = tipo.is_empty() || tipo == "default";
        let ordem = k.parse().unwrap_or(u32::MAX);
        v.push((!padrao, ordem, exe.replace('/', "\\")));
    }
    v.sort();
    let mut vistos = HashSet::new();
    (v.into_iter().map(|(_, _, e)| e))
        .filter(|e| vistos.insert(e.to_lowercase()))
        .collect()
}

/// Lê `appinfo.vdf` da raiz da Steam e devolve os exes de lançamento por appid.
/// Qualquer falha resulta em mapa vazio: a sugestão é opcional.
pub fn ler(raiz_steam: &Path, appids: &HashSet<u32>) -> HashMap<u32, Vec<String>> {
    let caminho = raiz_steam.join("appcache").join("appinfo.vdf");
    let grande = std::fs::metadata(&caminho).map_or(true, |m| m.len() > LIMITE_LEITURA);
    if grande || appids.is_empty() {
        return HashMap::new();
    }
    let Ok(dados) = std::fs::read(&caminho) else {
        return HashMap::new();
    };
    apps(&dados, appids)
        .unwrap_or_default()
        .into_iter()
        .map(|(id, v)| (id, exes_de_lancamento(&v)))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

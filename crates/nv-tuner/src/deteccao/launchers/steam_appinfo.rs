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

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    /// Monta KeyValues binário; `nomes` = tabela da versão 29.
    pub(crate) enum No {
        Obj(&'static str, Vec<No>),
        Txt(&'static str, &'static str),
        Int(&'static str, i32),
    }

    fn chave(out: &mut Vec<u8>, k: &str, nomes: &mut Option<Vec<String>>) {
        match nomes {
            Some(n) => {
                let i = n.iter().position(|x| x == k).unwrap_or_else(|| {
                    n.push(k.into());
                    n.len() - 1
                });
                out.extend((i as u32).to_le_bytes());
            }
            None => {
                out.extend(k.as_bytes());
                out.push(0);
            }
        }
    }

    fn kv(out: &mut Vec<u8>, nos: &[No], nomes: &mut Option<Vec<String>>) {
        for n in nos {
            match n {
                No::Obj(k, filhos) => {
                    out.push(0);
                    chave(out, k, nomes);
                    kv(out, filhos, nomes);
                }
                No::Txt(k, v) => {
                    out.push(1);
                    chave(out, k, nomes);
                    out.extend(v.as_bytes());
                    out.push(0);
                }
                No::Int(k, v) => {
                    out.push(2);
                    chave(out, k, nomes);
                    out.extend(v.to_le_bytes());
                }
            }
        }
        out.push(8);
    }

    /// Arquivo completo com os apps dados.
    pub(crate) fn arquivo(magic: u32, apps: &[(u32, Vec<No>)]) -> Vec<u8> {
        let mut nomes = (magic == MAGIC_29).then(Vec::new);
        let mut corpo = Vec::new();
        for (id, nos) in apps {
            let mut app = vec![0u8; 4 + 4 + 8 + 20 + 4];
            if magic != MAGIC_27 {
                app.extend([0u8; 20]);
            }
            kv(&mut app, nos, &mut nomes);
            corpo.extend(id.to_le_bytes());
            corpo.extend((app.len() as u32).to_le_bytes());
            corpo.extend(app);
        }
        corpo.extend(0u32.to_le_bytes());
        let mut out = Vec::new();
        out.extend(magic.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        let cab = if magic == MAGIC_29 { 16 } else { 8 };
        if nomes.is_some() {
            out.extend(((cab + corpo.len()) as u64).to_le_bytes());
        }
        out.extend(corpo);
        if let Some(n) = nomes {
            out.extend((n.len() as u32).to_le_bytes());
            for s in n {
                out.extend(s.as_bytes());
                out.push(0);
            }
        }
        out
    }

    pub(crate) fn lancamento(n: &'static str, exe: &'static str, extra: Vec<No>) -> No {
        let mut filhos = vec![No::Txt("executable", exe)];
        filhos.extend(extra);
        No::Obj(n, filhos)
    }

    pub(crate) fn app(lancamentos: Vec<No>) -> Vec<No> {
        vec![No::Obj(
            "appinfo",
            vec![
                No::Int("appid", 1),
                No::Obj("config", vec![No::Obj("launch", lancamentos)]),
            ],
        )]
    }

    fn so(ids: &[u32]) -> HashSet<u32> {
        ids.iter().copied().collect()
    }

    #[test]
    fn le_as_tres_versoes_e_pula_os_outros_apps() {
        for magic in [MAGIC_27, MAGIC_28, MAGIC_29] {
            let a = arquivo(
                magic,
                &[
                    (10, app(vec![lancamento("0", "outro.exe", vec![])])),
                    (
                        20,
                        app(vec![lancamento(
                            "0",
                            r"Engine\Binaries\Win64r\wwm.exe",
                            vec![],
                        )]),
                    ),
                ],
            );
            let m = apps(&a, &so(&[20])).unwrap();
            assert_eq!(m.len(), 1, "{magic:#x}");
            assert_eq!(
                exes_de_lancamento(&m[&20]),
                [r"Engine\Binaries\Win64r\wwm.exe"]
            );
        }
    }

    #[test]
    fn filtra_beta_sistema_tipo_e_link() {
        let cfg = |os: &'static str| No::Obj("config", vec![No::Txt("oslist", os)]);
        let a = arquivo(
            MAGIC_29,
            &[(
                1,
                app(vec![
                    lancamento("0", "Mac.app", vec![cfg("macos")]),
                    lancamento("1", "linux.exe", vec![cfg("linux")]),
                    lancamento(
                        "2",
                        "Beta.exe",
                        vec![No::Obj("config", vec![No::Txt("BetaKey", "test")])],
                    ),
                    lancamento("3", "Servidor.exe", vec![No::Txt("type", "server")]),
                    lancamento("4", "link2ea://launchgame/1", vec![]),
                    lancamento("5", "Opcao.exe", vec![No::Txt("type", "option1")]),
                    lancamento(
                        "6",
                        "Jogo/Bin/Jogo.exe",
                        vec![cfg("windows"), No::Txt("type", "default")],
                    ),
                ]),
            )],
        );
        let m = apps(&a, &so(&[1])).unwrap();
        assert_eq!(
            exes_de_lancamento(&m[&1]),
            [r"Jogo\Bin\Jogo.exe", "Opcao.exe"]
        );
    }

    #[test]
    fn arquivo_invalido_nao_entra_em_panico() {
        assert!(apps(&[], &so(&[1])).is_err());
        assert!(apps(&[1, 2, 3, 4, 5, 6, 7, 8], &so(&[1])).is_err());
        let mut a = arquivo(
            MAGIC_29,
            &[(1, app(vec![lancamento("0", "a.exe", vec![])]))],
        );
        for corte in 0..a.len() {
            let _ = apps(&a[..corte], &so(&[1]));
        }
        // Offset da tabela de nomes fora do arquivo.
        a[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(apps(&a, &so(&[1])).is_err());
    }
}

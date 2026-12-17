//! Manifesto `atualizacao.json` (§6.1).

use std::fmt;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::versao::Versao;
use crate::{LIMITE_MANIFESTO, LIMITE_MSI, PRODUTO, URL_REPOSITORIO};

/// Único `formato` aceito.
pub const FORMATO: u64 = 1;

/// Manifesto já validado por [`ler_manifesto`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifesto {
    pub versao: Versao,
    /// Sempre `nv-tuner-<versao>-x64.msi`.
    pub msi: String,
    pub tamanho: u64,
    /// 64 dígitos hexadecimais minúsculos.
    pub sha256: String,
}

impl Manifesto {
    /// URL do MSI, derivada da versão (nunca lida do manifesto).
    pub fn url_msi(&self) -> String {
        format!(
            "{URL_REPOSITORIO}/releases/download/v{}/{}",
            self.versao,
            nome_msi(self.versao)
        )
    }
}

/// Motivo de recusa do manifesto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroVerificacao {
    ManifestoGrande,
    /// JSON inválido, BOM, campo ausente/desconhecido ou tipo errado.
    ManifestoMalformado(String),
    FormatoDesconhecido(u64),
    ProdutoDiferente,
    VersaoInvalida,
    NomeMsiInvalido,
    TamanhoInvalido,
    Sha256Invalido,
}

impl fmt::Display for ErroVerificacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ErroVerificacao::*;
        match self {
            ManifestoGrande => f.write_str("manifesto maior que o limite"),
            ManifestoMalformado(m) => write!(f, "manifesto malformado: {m}"),
            FormatoDesconhecido(n) => write!(f, "formato desconhecido ({n})"),
            ProdutoDiferente => f.write_str("produto diferente"),
            VersaoInvalida => f.write_str("versão inválida"),
            NomeMsiInvalido => f.write_str("nome do MSI inválido"),
            TamanhoInvalido => f.write_str("tamanho inválido"),
            Sha256Invalido => f.write_str("SHA-256 inválido"),
        }
    }
}

impl std::error::Error for ErroVerificacao {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bruto {
    formato: u64,
    produto: String,
    versao: String,
    msi: String,
    tamanho: u64,
    sha256: String,
}

/// `nv-tuner-<versao>-x64.msi`.
///
/// Continua "nv-tuner" de propósito: as versões já instaladas exigem exatamente
/// este nome de arquivo (ver `PRODUTO`).
pub fn nome_msi(versao: Versao) -> String {
    format!("nv-tuner-{versao}-x64.msi")
}

/// `instalacao-<versao>.log`.
pub fn nome_log(versao: Versao) -> String {
    format!("instalacao-{versao}.log")
}

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use fmt::Write;
    let mut s = String::with_capacity(64);
    for x in Sha256::digest(bytes) {
        let _ = write!(s, "{x:02x}");
    }
    s
}

/// JSON canônico do manifesto (usado pelo exemplo `manifesto`, na publicação).
pub fn gerar_manifesto_json(versao: Versao, tamanho: u64, sha256: &str) -> String {
    format!(
        "{{\n  \"formato\": {FORMATO},\n  \"produto\": \"{PRODUTO}\",\n  \"versao\": \"{versao}\",\n  \"msi\": \"{}\",\n  \"tamanho\": {tamanho},\n  \"sha256\": \"{sha256}\"\n}}\n",
        nome_msi(versao)
    )
}

fn sha_valido(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Decodifica e valida o JSON do manifesto: limite de tamanho, sem BOM, só os
/// campos esperados, formato, produto, versão, nome do MSI, tamanho e SHA-256.
///
/// **Não prova a origem do manifesto**: a confiança vem do HTTPS (com a lista
/// de hosts permitidos) e da conta do GitHub que publica a release.
pub fn ler_manifesto(manifesto: &[u8]) -> Result<Manifesto, ErroVerificacao> {
    if manifesto.len() > LIMITE_MANIFESTO {
        return Err(ErroVerificacao::ManifestoGrande);
    }
    if manifesto.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(ErroVerificacao::ManifestoMalformado("BOM".into()));
    }
    let b: Bruto = serde_json::from_slice(manifesto)
        .map_err(|e| ErroVerificacao::ManifestoMalformado(e.to_string()))?;
    if b.formato != FORMATO {
        return Err(ErroVerificacao::FormatoDesconhecido(b.formato));
    }
    if b.produto != PRODUTO {
        return Err(ErroVerificacao::ProdutoDiferente);
    }
    let versao: Versao = b
        .versao
        .parse()
        .map_err(|_| ErroVerificacao::VersaoInvalida)?;
    if b.msi != nome_msi(versao) {
        return Err(ErroVerificacao::NomeMsiInvalido);
    }
    if !(1..=LIMITE_MSI).contains(&b.tamanho) {
        return Err(ErroVerificacao::TamanhoInvalido);
    }
    if !sha_valido(&b.sha256) {
        return Err(ErroVerificacao::Sha256Invalido);
    }
    Ok(Manifesto {
        versao,
        msi: b.msi,
        tamanho: b.tamanho,
        sha256: b.sha256,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    const SHA: &str = "3f2a9c0000000000000000000000000000000000000000000000000000000001";

    fn json(v: &str) -> String {
        gerar_manifesto_json(v.parse().unwrap(), 4_718_592, SHA)
    }

    #[test]
    fn manifesto_valido() {
        let r = ler_manifesto(json("0.1.0").as_bytes()).unwrap();
        assert_eq!(r.versao, Versao::nova(0, 1, 0));
        assert_eq!(r.msi, "nv-tuner-0.1.0-x64.msi");
        assert_eq!(
            r.url_msi(),
            "https://github.com/luansilvadb/frametune/releases/download/v0.1.0/nv-tuner-0.1.0-x64.msi"
        );
    }

    #[test]
    fn campos_fora_do_formato() {
        let base = json("0.1.0");
        type Caso = (String, fn(&ErroVerificacao) -> bool);
        let casos: Vec<Caso> = vec![
            (base.replace("\"formato\": 1", "\"formato\": 2"), |e| {
                matches!(e, ErroVerificacao::FormatoDesconhecido(2))
            }),
            (base.replace("\"nv-tuner\"", "\"outro\""), |e| {
                *e == ErroVerificacao::ProdutoDiferente
            }),
            (base.replace("x64.msi", "x86.msi"), |e| {
                *e == ErroVerificacao::NomeMsiInvalido
            }),
            (base.replace("4718592", "0"), |e| {
                *e == ErroVerificacao::TamanhoInvalido
            }),
            (base.replace("4718592", "67108865"), |e| {
                *e == ErroVerificacao::TamanhoInvalido
            }),
            (base.replace(SHA, &SHA.to_uppercase()), |e| {
                *e == ErroVerificacao::Sha256Invalido
            }),
            (base.replace("}", ", \"url\": \"https://x\"}"), |e| {
                matches!(e, ErroVerificacao::ManifestoMalformado(_))
            }),
            (base.replace("  \"tamanho\": 4718592,\n", ""), |e| {
                matches!(e, ErroVerificacao::ManifestoMalformado(_))
            }),
            (format!("\u{feff}{base}"), |e| {
                matches!(e, ErroVerificacao::ManifestoMalformado(_))
            }),
        ];
        for (corpo, ok) in casos {
            let e = ler_manifesto(corpo.as_bytes()).unwrap_err();
            assert!(ok(&e), "{corpo}: {e:?}");
        }
        let m = json("0.1.0").replace("0.1.0", "0.1");
        assert_eq!(
            ler_manifesto(m.as_bytes()),
            Err(ErroVerificacao::VersaoInvalida)
        );
    }

    #[test]
    fn campos_lidos_e_limite_de_tamanho() {
        let m = ler_manifesto(json("0.1.0").as_bytes()).unwrap();
        assert_eq!(m.versao, Versao::nova(0, 1, 0));
        assert_eq!(m.msi, "nv-tuner-0.1.0-x64.msi");
        assert_eq!(m.tamanho, 4_718_592);
        assert_eq!(m.sha256, SHA);

        // JSON válido (só espaços a mais), recusado apenas pelo limite.
        let grande = json("0.1.0") + &" ".repeat(LIMITE_MANIFESTO);
        assert_eq!(
            ler_manifesto(grande.as_bytes()),
            Err(ErroVerificacao::ManifestoGrande)
        );
        let invalido = json("0.1.0").replace("4718592", "0");
        assert_eq!(
            ler_manifesto(invalido.as_bytes()),
            Err(ErroVerificacao::TamanhoInvalido)
        );
    }

    #[test]
    fn hash_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

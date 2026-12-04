//! Regras do repositório: `regras/base.toml` da árvore de trabalho ou de outra
//! revisão (`git show`), sempre avaliado com o catálogo da árvore
//! (`regras/settings.toml`), que é o usado para gravar e para voltar.

use std::fmt;
use std::path::Path;
use std::process::Command;

use nv_tuner::nucleo::{Catalogo, ConjuntoRegras, ErroRegra, ErrosRegras};
use sha2::{Digest, Sha256};

/// De onde vêm as regras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origem {
    /// `regras/` da árvore de trabalho.
    Arvore,
    /// `regras/base.toml` de uma revisão do git (ex.: `3eb74b8`).
    Revisao(String),
}

impl Origem {
    /// Texto para o `meta.json` e os registros: `arvore` ou a revisão.
    pub fn texto(&self) -> &str {
        match self {
            Self::Arvore => "arvore",
            Self::Revisao(r) => r,
        }
    }
}

impl fmt::Display for Origem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arvore => f.write_str("árvore de trabalho"),
            Self::Revisao(r) => write!(f, "revisão {r}"),
        }
    }
}

/// Regras carregadas e validadas contra o catálogo da árvore.
#[derive(Debug, Clone)]
pub struct Regras {
    pub origem: Origem,
    /// sha-256 do `settings.toml` da origem (na revisão, só para a evidência:
    /// o catálogo usado é o da árvore).
    pub sha_settings: String,
    /// sha-256 do `base.toml` da origem.
    pub sha_base: String,
    conjunto: ConjuntoRegras,
    /// Texto do catálogo usado (o da árvore), copiado para a pasta do
    /// ambiente na primeira aplicação.
    catalogo_toml: String,
}

impl Regras {
    /// Catálogo e regras, como o avaliador e o motor os recebem.
    pub fn conjunto(&self) -> &ConjuntoRegras {
        &self.conjunto
    }

    /// sha-256 do catálogo usado para gravar e voltar (o da árvore).
    pub fn sha_catalogo(&self) -> String {
        sha256(&self.catalogo_toml)
    }

    pub(crate) fn catalogo_toml(&self) -> &str {
        &self.catalogo_toml
    }

    /// `meta.json.regras`: origem, sha-256 de settings e base, `git rev-parse
    /// HEAD` e se `regras/` está limpo (`git status --porcelain regras/`).
    /// Só lê; o que o git não responder vira `null`.
    pub fn meta(&self) -> serde_json::Value {
        let raiz = crate::raiz_repositorio();
        let commit = git(&raiz, &["rev-parse", "HEAD"])
            .ok()
            .map(|s| s.trim().to_owned());
        let limpo = git(&raiz, &["status", "--porcelain", "--", "regras"])
            .ok()
            .map(|s| s.trim().is_empty());
        serde_json::json!({
            "origem": self.origem.texto(),
            "sha_settings": self.sha_settings,
            "sha_base": self.sha_base,
            "sha_catalogo": self.sha_catalogo(),
            "commit": commit,
            "limpo": limpo,
        })
    }
}

/// sha-256 em hexadecimal (64 caracteres) do texto com fins de linha `\n`:
/// a árvore no Windows pode ter CRLF (`core.autocrlf`) e o `git show`, LF;
/// o mesmo conteúdo dá o mesmo sha nas duas origens.
pub(crate) fn sha256(texto: &str) -> String {
    let normal = texto.replace("\r\n", "\n");
    Sha256::digest(normal.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Carrega as regras da origem. Na revisão, o `base.toml` dela é avaliado com
/// o catálogo da árvore; se não carregar, o comando para.
pub fn carregar_regras(origem: &Origem) -> Result<Regras, String> {
    let raiz = crate::raiz_repositorio();
    let ler = |nome: &str| {
        std::fs::read_to_string(raiz.join("regras").join(nome))
            .map_err(|e| format!("regras/{nome}: {e}"))
    };
    let catalogo = ler("settings.toml")?;
    match origem {
        Origem::Arvore => {
            let base = ler("base.toml")?;
            let sha = sha256(&catalogo);
            com_catalogo_da_arvore(&catalogo, &base, Origem::Arvore, sha)
        }
        Origem::Revisao(rev) => {
            let base = git_show(&raiz, rev, "regras/base.toml")?;
            let settings = git_show(&raiz, rev, "regras/settings.toml")?;
            com_catalogo_da_arvore(&catalogo, &base, origem.clone(), sha256(&settings))
                .map_err(|e| format!("regras de {rev}: {e}"))
        }
    }
}

/// Regras a partir do texto (`settings.toml` e `base.toml`), com origem
/// [`Origem::Arvore`]. Usado para conferir que um `base.toml` proposto carrega.
pub fn regras_de_texto(settings: &str, base: &str) -> Result<Regras, String> {
    com_catalogo_da_arvore(settings, base, Origem::Arvore, sha256(settings))
}

/// `base` avaliado com o catálogo `catalogo` (o da árvore). Setting que a
/// origem usa e o catálogo não tem = setting removida ou renomeada (proibido
/// neste ciclo: o catálogo só cresce).
pub(crate) fn com_catalogo_da_arvore(
    catalogo: &str,
    base: &str,
    origem: Origem,
    sha_settings: String,
) -> Result<Regras, String> {
    let cat = Catalogo::from_toml("settings.toml", catalogo)
        .map_err(|e| format!("regras/settings.toml da árvore: {e}"))?;
    let revisao = matches!(origem, Origem::Revisao(_));
    let conjunto = ConjuntoRegras::carregar(cat, &[("base.toml", base)])
        .map_err(|e| texto_dos_erros(&e, revisao))?;
    Ok(Regras {
        origem,
        sha_settings,
        sha_base: sha256(base),
        conjunto,
        catalogo_toml: catalogo.to_owned(),
    })
}

fn texto_dos_erros(e: &ErrosRegras, revisao: bool) -> String {
    e.0.iter()
        .map(|x| match x {
            ErroRegra::SettingDesconhecida { regra, setting } if revisao => format!(
                "regra \"{regra}\": setting removida ou renomeada no catálogo da árvore \
                 (regras/settings.toml): \"{setting}\"; o catálogo só pode crescer neste ciclo"
            ),
            outro => outro.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Revisão aceita no `git show`: sem espaço, `:` ou opção (`-`).
fn validar_revisao(rev: &str) -> Result<(), String> {
    let ok = !rev.is_empty()
        && rev.len() <= 200
        && !rev.starts_with('-')
        && rev
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/~^-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!("revisão inválida: “{rev}”"))
    }
}

fn git_show(raiz: &Path, rev: &str, caminho: &str) -> Result<String, String> {
    validar_revisao(rev)?;
    git(
        raiz,
        &["show", "--no-textconv", &format!("{rev}:{caminho}")],
    )
    .map_err(|e| format!("git show {rev}:{caminho}: {e}"))
}

/// Roda o git na raiz do repositório (só leitura) e devolve a saída.
fn git(raiz: &Path, args: &[&str]) -> Result<String, String> {
    let saida = Command::new("git")
        .arg("-C")
        .arg(raiz)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !saida.status.success() {
        return Err(String::from_utf8_lossy(&saida.stderr).trim().to_owned());
    }
    String::from_utf8(saida.stdout).map_err(|e| format!("saída do git não é UTF-8: {e}"))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn hex64(s: &str) -> bool {
        s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
    }

    #[test]
    fn arvore_carrega() {
        let r = carregar_regras(&Origem::Arvore).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.origem, Origem::Arvore);
        assert!(hex64(&r.sha_settings) && hex64(&r.sha_base));
        assert!(hex64(&r.sha_catalogo()));
        assert_eq!(r.sha_settings, r.sha_catalogo());
        assert!(!r.conjunto().regras.is_empty());
        assert!(
            r.conjunto()
                .regras
                .iter()
                .any(|x| x.id == "energia-desempenho-maximo-por-jogo")
        );
    }

    #[test]
    fn catalogo_e_o_da_arvore() {
        let catalogo =
            std::fs::read_to_string(crate::raiz_repositorio().join("regras/settings.toml"))
                .unwrap();
        let regra = |setting: &str, valor: &str| {
            format!(
                r#"versao_schema = 1

[[regra]]
id = "teste"
descricao = "teste"
status = "estavel"
escopo = "global"
impacto_visual = "nenhum"
prioridade = 50
motivo = "teste"
evidencia = "teste"

[regra.aplicar]
{setting} = "{valor}"
"#
            )
        };
        let rev = || Origem::Revisao("abc1234".into());
        let ok = com_catalogo_da_arvore(&catalogo, &regra("shader_cache", "on"), rev(), "x".into())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ok.origem, rev());
        assert_eq!(ok.conjunto().regras.len(), 1);
        // O catálogo usado é o da árvore, não o da revisão.
        assert_eq!(ok.sha_catalogo(), sha256(&catalogo));
        assert_eq!(ok.sha_settings, "x");

        let erro = com_catalogo_da_arvore(&catalogo, &regra("nao_existe", "on"), rev(), "x".into())
            .unwrap_err();
        assert!(erro.contains("setting removida ou renomeada"), "{erro}");
        assert!(erro.contains("nao_existe"), "{erro}");
    }

    #[test]
    fn sha_ignora_crlf() {
        assert_eq!(sha256("a\r\nb\n"), sha256("a\nb\n"));
        assert_ne!(sha256("a\nb\n"), sha256("a\nc\n"));
        assert_eq!(
            sha256(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn revisao_sem_opcao_nem_caminho() {
        assert!(validar_revisao("3eb74b8").is_ok());
        assert!(validar_revisao("v0.12.0").is_ok());
        assert!(validar_revisao("HEAD~1").is_ok());
        assert!(validar_revisao("--output=x").is_err());
        assert!(validar_revisao("a:b").is_err());
        assert!(validar_revisao("a b").is_err());
        assert!(validar_revisao("").is_err());
    }

    #[test]
    fn de_texto_usa_o_catalogo_dado() {
        let raiz = crate::raiz_repositorio();
        let s = std::fs::read_to_string(raiz.join("regras/settings.toml")).unwrap();
        let b = std::fs::read_to_string(raiz.join("regras/base.toml")).unwrap();
        let r = regras_de_texto(&s, &b).unwrap_or_else(|e| panic!("{e}"));
        let arvore = carregar_regras(&Origem::Arvore).unwrap();
        assert_eq!(r.sha_base, arvore.sha_base);
        assert_eq!(r.conjunto(), arvore.conjunto());
    }

    #[test]
    #[ignore = "precisa do histórico do git (3eb74b8)"]
    fn revisao_3eb74b8() {
        let r =
            carregar_regras(&Origem::Revisao("3eb74b8".into())).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.conjunto().regras.len(), 9);
        assert!(hex64(&r.sha_settings) && hex64(&r.sha_base));
    }
}

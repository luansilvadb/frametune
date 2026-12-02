//! URL permitida (U-04): só HTTPS para os hosts do GitHub, inclusive nos
//! redirecionamentos.

use crate::HOSTS_PERMITIDOS;

// ---------------------------------------------------------------- URL (U-04)

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroUrl {
    NaoHttps,
    Credenciais,
    Porta,
    HostNaoPermitido(String),
    Malformada,
}

/// URL já conferida: `https://<host permitido><caminho>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlPermitida {
    pub host: String,
    /// Caminho com consulta (começa por `/`).
    pub caminho: String,
}

/// Confere uma URL absoluta (inclusive `Location` de redirecionamento).
pub fn politica_url(url: &str) -> Result<UrlPermitida, ErroUrl> {
    if url
        .bytes()
        .any(|b| b.is_ascii_control() || b == b' ' || b == b'\\')
    {
        return Err(ErroUrl::Malformada);
    }
    let (esquema, resto) = url.split_once("://").ok_or(ErroUrl::Malformada)?;
    if !esquema.eq_ignore_ascii_case("https") {
        return Err(ErroUrl::NaoHttps);
    }
    let fim = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let (autoridade, caminho) = resto.split_at(fim);
    if autoridade.contains('@') {
        return Err(ErroUrl::Credenciais);
    }
    let host = match autoridade.rsplit_once(':') {
        Some((h, "443")) => h,
        Some(_) => return Err(ErroUrl::Porta),
        None => autoridade,
    };
    let host = host.to_ascii_lowercase();
    if !HOSTS_PERMITIDOS.contains(&host.as_str()) {
        return Err(ErroUrl::HostNaoPermitido(host));
    }
    let caminho = caminho.split('#').next().unwrap_or("");
    let caminho = if caminho.starts_with('/') {
        caminho.to_string()
    } else {
        format!("/{caminho}")
    };
    Ok(UrlPermitida { host, caminho })
}

/// Resolve um `Location` (absoluto ou relativo à raiz do host atual) e aplica a política.
pub fn resolver_redirecionamento(
    atual: &UrlPermitida,
    location: &str,
) -> Result<UrlPermitida, ErroUrl> {
    if location.starts_with('/') && !location.starts_with("//") {
        politica_url(&format!("https://{}{location}", atual.host))
    } else {
        politica_url(location)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn url_permitida() {
        let u = politica_url(crate::URL_MANIFESTO).unwrap();
        assert_eq!(u.host, "github.com");
        assert!(politica_url("https://release-assets.githubusercontent.com:443/a?b=1").is_ok());
        assert_eq!(politica_url("http://github.com/x"), Err(ErroUrl::NaoHttps));
        assert_eq!(
            politica_url("https://u:p@github.com/x"),
            Err(ErroUrl::Credenciais)
        );
        assert_eq!(
            politica_url("https://github.com:8443/x"),
            Err(ErroUrl::Porta)
        );
        assert!(matches!(
            politica_url("https://evil.githubusercontent.com/x"),
            Err(ErroUrl::HostNaoPermitido(_))
        ));
        assert!(matches!(
            politica_url("https://github.com.evil.com/x"),
            Err(ErroUrl::HostNaoPermitido(_))
        ));
        assert_eq!(
            resolver_redirecionamento(&u, "/outro").unwrap().caminho,
            "/outro"
        );
        assert!(resolver_redirecionamento(&u, "//evil.com/x").is_err());
    }
}

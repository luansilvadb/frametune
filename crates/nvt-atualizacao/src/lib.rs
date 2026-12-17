//! Núcleo puro da atualização do FrameTune: manifesto, versões e URLs
//! permitidas.
//!
//! Sem Windows, sem rede e sem E/S: só funções sobre bytes e estruturas. O app
//! (`nv-tuner`) lê o manifesto; o exemplo `manifesto`, usado na publicação,
//! grava o arquivo e o confere com esse mesmo leitor.

pub mod manifesto;
pub mod politica;
pub mod versao;

pub use manifesto::{
    ErroVerificacao, Manifesto, gerar_manifesto_json, ler_manifesto, nome_log, nome_msi, sha256_hex,
};
pub use politica::{ErroUrl, UrlPermitida, politica_url};
pub use versao::Versao;

/// Nome exato do produto no manifesto.
///
/// Fica "nv-tuner" mesmo com o app chamado FrameTune: as versões já
/// instaladas recusam um manifesto com outro produto e param de atualizar.
/// Vale o mesmo para o nome do MSI em [`manifesto`].
pub const PRODUTO: &str = "nv-tuner";

/// Base fixa das releases (nunca lida da rede). O repositório antigo
/// (`luansilvadb/nv-tuner`) redireciona para este; as versões até a 0.11.0
/// dependem desse redirecionamento, então nunca crie outro repositório com
/// aquele nome.
pub const URL_REPOSITORIO: &str = "https://github.com/luansilvadb/frametune";

/// URL fixa do manifesto da release Latest (§6.1).
pub const URL_MANIFESTO: &str =
    "https://github.com/luansilvadb/frametune/releases/latest/download/atualizacao.json";

/// Hosts exatos aceitos, inclusive em redirecionamentos (U-04).
pub const HOSTS_PERMITIDOS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Máximo de saltos de redirecionamento (U-04).
pub const MAX_REDIRECIONAMENTOS: u8 = 5;

/// Limites de tamanho (U-06).
pub const LIMITE_MANIFESTO: usize = 16 * 1024;
pub const LIMITE_MSI: u64 = 64 * 1024 * 1024;

#[cfg(test)]
mod testes_url {
    use super::*;

    #[test]
    fn manifesto_vem_da_release_latest_do_repositorio() {
        assert_eq!(
            URL_MANIFESTO,
            format!("{URL_REPOSITORIO}/releases/latest/download/atualizacao.json")
        );
    }
}

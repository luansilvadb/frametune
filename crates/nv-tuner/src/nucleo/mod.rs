//! Núcleo do FrameTune.
//!
//! Contém o modelo de domínio puro (sem FFI nem E/S de sistema): o que a GPU
//! sabe fazer, o que se sabe sobre cada jogo, o que o usuário prefere, as
//! regras declarativas e o avaliador que transforma tudo isso em um plano de
//! configuração a ser aplicado no driver.

pub mod capabilities;
mod carga;
pub mod catalogo;
pub mod correcoes;
pub mod evaluator;
pub mod explicacao;
pub mod facts;
pub mod jogos;
pub mod plan;
pub mod preferences;
pub mod rules;
pub mod versao;

pub use capabilities::{Arquitetura, Capabilities, EstadoHags, EstadoVrr};
pub use catalogo::{AlvoAmbiente, Catalogo, DefSetting, Faixa, PreferenciaGovernante};
pub use correcoes::{CorrecaoDriver, PerfilAlvo, RuimDriver};
pub use evaluator::{avaliar, limite_vrr};
pub use explicacao::{
    Falha, MotivoDeclarado, MotivoNaoAplicada, RegraAplicada, RegraNaoAplicada, ResumoJogo,
    TipoMotivo,
};
pub use facts::{Api, GameFacts};
pub use jogos::{
    Anticheat, BaseJogos, ErroJogo, ErrosJogos, IdJogo, JOGOS_TOML, JogoCurado, Orientacao,
};
pub use plan::{Descarte, Origem, Plan, SettingChange};
pub use preferences::{Alvo, Preferences};
pub use rules::{
    Condicoes, ConjuntoRegras, ErroRegra, ErrosRegras, Escopo, ImpactoVisual, Rule, Status,
    ValorAcao,
};
pub use versao::Versao;

/// Conteúdo de `regras/settings.toml`, embutido no binário.
pub const SETTINGS_TOML: &str = include_str!("../../../../regras/settings.toml");

/// Conteúdo de `regras/base.toml`, embutido no binário.
pub const BASE_TOML: &str = include_str!("../../../../regras/base.toml");

/// Arquivos de regras embutidos, `(nome, conteúdo)`, na ordem de carga.
pub const REGRAS_EMBUTIDAS: &[(&str, &str)] = &[("base.toml", BASE_TOML)];

impl ConjuntoRegras {
    /// Catálogo e regras embutidos (`regras/settings.toml` + `regras/base.toml`).
    /// O parse e a validação rodam uma vez por processo; cada chamada devolve um clone.
    pub fn embutido() -> Result<Self, ErrosRegras> {
        static CACHE: std::sync::OnceLock<Result<ConjuntoRegras, ErrosRegras>> =
            std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| Self::from_toml(SETTINGS_TOML, REGRAS_EMBUTIDAS))
            .clone()
    }
}

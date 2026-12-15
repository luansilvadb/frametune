//! Ambiente de medição do `nvt-medir`: aplica as regras da árvore de trabalho
//! (ou de outra revisão) com o avaliador e o motor da biblioteca `nv_tuner`,
//! sem a janela, guarda os originais, confere a base antes de cada sessão e
//! desfaz tudo no fim.
//!
//! - [`carregar_regras`]: `regras/` da árvore ou de uma revisão (`git show`),
//!   sempre com o catálogo da árvore.
//! - [`Ambiente`]: fatos congelados ([`DrsCongelado`]), preparo do jogo de
//!   teste, aplicação, conferência e Desfazer, com os originais numa pasta
//!   dada (o medidor passa `local/medicao/ambiente/`).
//! - [`conferir_frametune`]: o FrameTune instalado tem de estar desligado e
//!   fechado (só lê `%ProgramData%\nv-tuner`).
//! - [`tela`]: Hz e resolução atuais, só leitura. [`Vigilia`]: o PC não dorme
//!   durante as sessões.
//! - [`Efetivo`]: VBS, HVCI, mitigações de CPU e HAGS de fato ligados neste
//!   boot ([`IdBoot`]), só leitura. [`levantar`]: jogos e anticheats
//!   instalados, para a trava de [`Levantamento::impedimentos`] (o que
//!   bloqueia: anticheat que exige a proteção, segundo a fonte oficial, ou
//!   leitura que falhou) e os [`Levantamento::avisos`] (o que só se avisa).
//!
//! Só desenvolvimento: não entra no MSI. Nada aqui chama `motor::tela`.

mod ambiente;
mod arquivo;
mod congelado;
mod efetivo;
mod frametune;
mod jogo_teste;
mod preparo;
mod regras;
mod retrato;
mod tela;
mod trava;
mod vigilia;

pub use ambiente::{Ambiente, Etapa, Relato, etapas, pendente};
pub use arquivo::{apagar as apagar_json, gravar as gravar_json, gravar_bytes, ler as ler_json};
pub use congelado::DrsCongelado;
pub use efetivo::{Efetivo, IdBoot, recursos_de_hipervisor, vbs_travado};
pub use frametune::conferir_frametune;
pub use jogo_teste::{
    EXES_DE_TESTE, ID_JOGO_DE_TESTE, JogoTeste, PERFIL_TESTE, base_jogo_de_teste,
    entrada_do_jogo_de_teste,
};
/// Gravação no registro com os originais guardados antes: o mesmo motor do
/// **Desfazer tudo** do app.
pub use nv_tuner::motor::{Estado, Resultado, sistema};
pub use nv_tuner::nucleo::catalogo::Raiz;
pub use preparo::{apps_do_perfil_de_teste, exes_de_teste_no_drs};
pub use regras::{Origem, Regras, carregar_regras, regras_de_texto};
pub use tela::{Tela, tela};
pub use trava::{Achado, Levantamento, Protecao, levantar};
pub use vigilia::Vigilia;

/// Raiz do repositório (onde ficam `regras/` e `.git`). O kit só roda de
/// dentro do repositório em que foi compilado.
pub fn raiz_repositorio() -> std::path::PathBuf {
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    crate_dir
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap_or(crate_dir)
        .to_path_buf()
}

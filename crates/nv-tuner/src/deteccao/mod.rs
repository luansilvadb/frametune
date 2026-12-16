//! Detecção do ambiente (somente leitura).
//!
//! - GPU e capacidades: [`arch_facts`] converte a arquitetura informada pela
//!   NVAPI em fatos de hardware ([`GpuArchFacts`]).
//! - Jogos e bibliotecas: [`varrer_bibliotecas`] executa os scanners de Steam,
//!   Riot, Epic, GOG, Ubisoft, EA, Battle.net, Xbox e o genérico pelas chaves de
//!   desinstalação, devolvendo [`DetectedGame`] deduplicados.
//! - Fatos do jogo: [`facts::analisar_com_lista_de_processos`] levanta exe
//!   principal, API gráfica, DLSS,
//!   Reflex e anticheat ([`GameTraits`]), cada fato com [`Confianca`].
//! - HAGS: [`hags::ler`] diz se a placa suporta e se está ligado neste boot.
//! - Placa NVIDIA: [`placas::nvidia_presente`], com ou sem driver instalado.
//! - Processador: [`processador::ler`], nome e núcleos físicos.
//! - BIOS: [`smbios::ler`] lê chassi, placa-mãe e memória; [`xmp::verificar`]
//!   diz se o XMP/EXPO está desligado, pela velocidade vendida que
//!   [`part_number::decodificar`] tira do código da peça.
//!
//! Os tipos aqui são independentes de [`crate::nucleo`] e do `nvt-drs`; a
//! conversão fica em [`crate::motor::varredura`].

pub mod arch;
pub mod facts;
pub mod hags;
pub mod lacunas;
pub mod launchers;
pub mod model;
pub mod part_number;
pub mod placas;
pub mod processador;
pub mod processos;
pub mod registro;
pub mod smbios;
pub mod vdf;
pub mod xmp;

pub use arch::{CustoTransformer, FamiliaGpu, GpuArchFacts, arch_facts};
pub use facts::{
    AnaliseJogo, ApiGrafica, CandidatoExe, Confianca, DllNvidia, Fato, FatoAnticheat, FatosDlss,
    GameTraits, MotivoExe,
};
pub use lacunas::Lacunas;
pub use launchers::{FalhaScanner, RelatorioVarredura};
pub use model::{DetectedGame, Launcher, deduplicar, pasta_canonica};
pub use processos::{
    ANTICHEAT_SO_DURANTE_JOGO, FonteProcessos, ListaIndisponivel, Processo, ProcessosDoSistema,
    ProcessosFalsos, em_execucao, listar_processos,
};
pub use registro::ServicosSistema;

/// Varre todas as bibliotecas de jogos instaladas.
pub fn varrer_bibliotecas() -> RelatorioVarredura {
    launchers::varrer_tudo()
}

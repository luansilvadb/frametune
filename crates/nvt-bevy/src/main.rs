//! `nvt-bevy`: simulador Bevy para o kit de medição, em Direct3D 12 (janela
//! sem borda) ou Vulkan (tela cheia exclusiva), com a mesma cena nas duas
//! APIs: uma cidade procedural (veja [`cena`]) com as quatro fases de carga
//! do `nvt-sim` ([`nvt_cena::carga`]), sem limite de FPS e sem V-Sync
//! (`PresentMode::Immediate`).
//!
//! ```text
//! nvt-bevy [--api dx12|vulkan] [--segundos 12] [--ciclo 6] [--aquecer 2] [--quadros arquivo]
//!          [--variantes 64] [--latencia 1|2] [--pipeline] [--semente 1] [--janela]
//! ```
//!
//! A cena depende só do tempo e da semente; antes do t0 o simulador compila
//! todas as pipelines ([`fases`]) e aquece na carga pesada. No fim grava o
//! `.quadros` (`inicio,amostra` em QPC, [`registro`]) e imprime uma linha
//! JSON com o resumo ([`saida`]), no contrato do `nvt-cena` lido pelo
//! `nvt-medir`.
//!
//! Códigos de saída: 0 = medição completa; 1 = erro de execução (inclusive
//! pânico do Bevy ou do wgpu e janela fechada antes do fim); 2 = opção
//! inválida.

mod app;
mod cena;
mod cpu;
mod fases;
mod janela;
mod material;
mod registro;
mod saida;

use std::process::ExitCode;
use std::sync::Arc;

use nvt_cena::Opcoes;

use registro::{Comum, Dados};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let o = match nvt_cena::opcoes(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("erro: {e}");
            return ExitCode::from(2);
        }
    };
    sair_com_erro_em_panico();
    match rodar(&o) {
        Ok(linha) => {
            println!("{linha}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(1)
        }
    }
}

/// Roda o `App` até o fim da medição e devolve a linha do resumo.
fn rodar(o: &Opcoes) -> Result<String, String> {
    let dx12 = app::compilador_dx12(o.api)?;
    let comum = Comum(Arc::new(Dados::novo(o.segundos)));
    let mut app = app::montar(o, &comum, dx12);
    let _ = app.run();
    saida::concluir(o, &comum)
}

/// Pânico em qualquer thread (sistema do Bevy, render, wgpu) encerra com o
/// código de erro de execução, depois da mensagem de sempre.
fn sair_com_erro_em_panico() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        anterior(info);
        std::process::exit(1);
    }));
}

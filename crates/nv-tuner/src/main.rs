//! nv-tuner: ajusta o perfil do driver NVIDIA (um app só).
//!
//! - sem argumentos: abre a janela (pede administrador se precisar);
//! - `--aplicar`: aplica sem janela e sai (tarefa agendada no logon);
//! - `--plano`: só lê e mostra o que seria aplicado (não grava nada).

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod elevacao;
mod janela;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            if !elevacao::administrador() {
                // Reabre como administrador (pede confirmação do Windows) e sai.
                if let Err(e) = elevacao::reabrir_como_administrador() {
                    eprintln!("nv-tuner: {e}");
                    std::process::exit(1);
                }
                return;
            }
            janela::abrir();
        }
        ["--aplicar"] => std::process::exit(nv_tuner::app::aplicar_sem_janela()),
        ["--plano"] => std::process::exit(nv_tuner::app::mostrar_plano()),
        _ => {
            eprintln!("uso: nv-tuner [--aplicar | --plano]");
            std::process::exit(2);
        }
    }
}

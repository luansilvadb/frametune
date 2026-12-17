//! FrameTune: ajusta o perfil do driver NVIDIA (um app só).
//!
//! - sem argumentos: abre a janela (pede administrador se precisar);
//! - `--aplicar`: aplica sem janela e sai (tarefa agendada, no logon e depois
//!   de instalar um driver NVIDIA); com a janela aberta, deixa para depois;
//! - `--plano`: só lê e mostra o que seria aplicado (não grava nada).
//!
//! Internos (não documentados no uso):
//! - `--abrir-para <SID>`: chamado pelo MSI no fim da instalação; abre o app
//!   na sessão desse usuário sem um segundo UAC;
//! - `--instalar <msi> <exe>`: cópia de espera da atualização; roda o MSI e
//!   reabre `exe` se a instalação não terminar bem;
//! - `--criar-tarefa`: chamado pelo MSI; registra a tarefa agendada.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod elevacao;
mod instancia;
mod janela;

use nv_tuner::exclusao;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            // Já aberta: traz a janela para frente em vez de abrir outra
            // (e antes do UAC, para não pedir confirmação à toa).
            if instancia::ja_aberta() {
                instancia::focar_existente();
                return;
            }
            if !elevacao::administrador() {
                // Reabre como administrador (pede confirmação do Windows) e sai.
                if let Err(e) = elevacao::reabrir_como_administrador() {
                    eprintln!("nv-tuner: {e}");
                    std::process::exit(1);
                }
                return;
            }
            // Duas aberturas quase juntas passam pela checagem acima: a
            // segunda perde aqui e só foca a primeira.
            let Some(_trava) = instancia::travar() else {
                instancia::focar_existente();
                return;
            };
            // Para o `--aplicar`, de qualquer sessão, saber que há janela
            // aberta. A thread de trabalho espera um `--aplicar` em andamento
            // antes de ler o estado. Se o mutex falhar, a janela abre igual.
            let _aberta = exclusao::publicar(exclusao::NOMES.janela);
            janela::abrir();
        }
        ["--aplicar"] => std::process::exit(nv_tuner::app::aplicar_sem_janela()),
        ["--plano"] => std::process::exit(nv_tuner::app::mostrar_plano()),
        ["--abrir-para", sid] => nv_tuner::atualizacao::abrir::abrir_para(sid),
        ["--criar-tarefa"] => {
            if let Err(e) = nv_tuner::tarefa::criar() {
                eprintln!("nv-tuner: {e}");
                std::process::exit(1);
            }
        }
        ["--instalar", msi, exe] => {
            if let Err(e) = nv_tuner::atualizacao::instalar_e_esperar(msi.as_ref(), exe.as_ref()) {
                eprintln!("nv-tuner: {e}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("uso: nv-tuner [--aplicar | --plano]");
            std::process::exit(2);
        }
    }
}

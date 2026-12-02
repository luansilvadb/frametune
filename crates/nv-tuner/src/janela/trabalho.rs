//! Thread de trabalho: dona do [`App`], executa os comandos da janela em
//! ordem e devolve eventos. A janela nunca bloqueia em E/S.

use std::sync::mpsc::{Receiver, Sender, channel};

use nv_tuner::app::{App, Painel, Recusa};
use nv_tuner::atualizacao;
use nv_tuner::nucleo::Preferences;
use nvt_atualizacao::Manifesto;

use super::textos;

#[derive(Debug, Clone)]
pub enum Comando {
    Aplicar,
    Desfazer,
    Religar,
    Preferencias(Preferences),
    Atualizar(Manifesto),
}

#[derive(Debug, Clone)]
pub enum Evento {
    Painel(Box<Painel>),
    Mensagem(textos::Mensagem),
    /// Versão nova disponível.
    Atualizacao(Manifesto),
    /// O instalador foi iniciado: fechar a janela.
    Sair,
    /// Terminou o comando atual.
    Livre,
}

/// Inicia a thread. Ao começar: aplica (se ligado), lê o painel e confere
/// se há versão nova.
pub fn iniciar() -> (Sender<Comando>, Receiver<Evento>) {
    let (tx_cmd, rx_cmd) = channel::<Comando>();
    let (tx, rx) = channel::<Evento>();
    std::thread::spawn(move || {
        let mut app = match App::carregar() {
            Ok(a) => a,
            Err(e) => {
                let _ = tx.send(Evento::Mensagem(textos::Mensagem::erro(format!(
                    "Regras inválidas: {e}"
                ))));
                return;
            }
        };
        let painel = |app: &App| Evento::Painel(Box::new(app.painel()));
        if app.estado.ligado {
            match app.aplicar() {
                Ok(r) if r.confirmadas > 0 || !r.falhas.is_empty() => {
                    let _ = tx.send(Evento::Mensagem(textos::resultado(&Ok(r))));
                }
                Err(e @ (Recusa::Outro(_) | Recusa::Driver(_))) => {
                    let _ = tx.send(Evento::Mensagem(textos::resultado(&Err(e))));
                }
                _ => {}
            }
        }
        let _ = tx.send(painel(&app));
        let _ = tx.send(Evento::Livre);
        match atualizacao::verificar() {
            Ok(Some(m)) => {
                let _ = tx.send(Evento::Atualizacao(m));
            }
            Ok(None) => {}
            Err(e) => eprintln!("verificação de atualização: {e}"),
        }
        for c in rx_cmd {
            let r = match c {
                Comando::Aplicar => app.aplicar(),
                Comando::Desfazer => app.desfazer(),
                Comando::Religar => app.religar(),
                Comando::Preferencias(p) => app.definir_preferencias(p),
                Comando::Atualizar(m) => match atualizacao::instalar(&m) {
                    Ok(()) => {
                        let _ = tx.send(Evento::Sair);
                        return;
                    }
                    Err(e) => Err(Recusa::Outro(format!("atualização: {e}"))),
                },
            };
            let _ = tx.send(Evento::Mensagem(textos::resultado(&r)));
            let _ = tx.send(painel(&app));
            let _ = tx.send(Evento::Livre);
        }
    });
    (tx_cmd, rx)
}

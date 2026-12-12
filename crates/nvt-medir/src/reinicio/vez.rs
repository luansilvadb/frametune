//! A vez de mexer na campanha: um comando por vez, mesmo em janelas
//! diferentes. Com a campanha rodando sozinha, o `nvt-medir voltar` de outra
//! janela pede que ela pare e só então desfaz; juntos, os dois gravariam o
//! registro ao mesmo tempo.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::ambiente::interrupcao;

const ARQUIVO: &str = "em-uso";
const PARAR: &str = "parar";
/// `ERROR_SHARING_VIOLATION`.
const EM_USO: i32 = 32;

/// Enquanto existir, só este processo mexe na campanha. É um arquivo aberto
/// sem compartilhar: o Windows o solta sozinho se o processo morrer.
#[derive(Debug)]
pub struct Vez(#[expect(dead_code, reason = "só segura o arquivo aberto")] File);

/// `None` = outro comando está com ela.
fn tentar(raiz: &Path) -> Result<Option<Vez>, String> {
    let arquivo = raiz.join(ARQUIVO);
    let r = std::fs::create_dir_all(raiz).and_then(|()| {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&arquivo)
    });
    match r {
        Ok(f) => Ok(Some(Vez(f))),
        Err(e) if e.raw_os_error() == Some(EM_USO) => Ok(None),
        Err(e) => Err(format!("{}: {e}", arquivo.display())),
    }
}

fn esperar(raiz: &Path, limite: Duration) -> Result<Option<Vez>, String> {
    let inicio = Instant::now();
    loop {
        match tentar(raiz)? {
            None if inicio.elapsed() < limite => std::thread::sleep(Duration::from_millis(200)),
            r => return Ok(r),
        }
    }
}

/// A vez, ou erro se outro comando estiver rodando.
pub fn pegar(raiz: &Path) -> Result<Vez, String> {
    // A folga é para um antivírus que abra o arquivo por um instante.
    esperar(raiz, Duration::from_secs(2))?.ok_or_else(|| {
        "a campanha já está rodando em outra janela; para parar, `nvt-medir voltar`".into()
    })
}

/// Pede que o comando em andamento pare e espera ele soltar a vez.
pub fn assumir(raiz: &Path, limite: Duration) -> Result<Vez, String> {
    if let Some(v) = tentar(raiz)? {
        return Ok(v);
    }
    println!("a campanha está rodando em outra janela: pedindo que pare…");
    let marca = raiz.join(PARAR);
    std::fs::write(&marca, "").map_err(|e| format!("{}: {e}", marca.display()))?;
    esperar(raiz, limite)?.ok_or_else(|| {
        format!(
            "a campanha não parou em {} s: feche a janela dela e rode `nvt-medir voltar` de novo",
            limite.as_secs()
        )
    })
}

/// Um `nvt-medir voltar` pediu que a campanha pare?
pub fn parada_pedida(raiz: &Path) -> bool {
    raiz.join(PARAR).exists()
}

/// Esquece um pedido de parada já atendido.
pub fn limpar(raiz: &Path) {
    let _ = std::fs::remove_file(raiz.join(PARAR));
}

/// Transforma o pedido de parada num Ctrl+C deste processo, até ele acabar.
pub fn vigiar(raiz: &Path) {
    let raiz = raiz.to_path_buf();
    std::thread::spawn(move || {
        while !parada_pedida(&raiz) {
            std::thread::sleep(Duration::from_secs(1));
        }
        interrupcao::pedir();
    });
}

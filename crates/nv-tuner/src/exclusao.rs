//! A janela e o `--aplicar` não mexem no estado ao mesmo tempo.
//!
//! A tarefa agendada roda o `--aplicar` como SYSTEM na sessão 0, fora do
//! alcance da trava de instância única (`Local\`). A janela guarda o estado em
//! memória e o grava por cima do arquivo: o que o `--aplicar` gravasse com ela
//! aberta, originais do Desfazer inclusive, se perderia.
//!
//! São dois mutexes `Global\`, que valem por existir (ninguém toma posse).
//! Cada lado publica o seu **antes** de conferir o do outro, e assim pelo menos
//! um dos dois enxerga o outro:
//!
//! - a janela publica [`Nomes::janela`] e, antes de ler o estado, espera
//!   [`Nomes::aplicar`] sumir por no máximo [`ESPERA_APLICAR`];
//! - o `--aplicar` publica [`Nomes::aplicar`] e confere [`Nomes::janela`]: se
//!   existir, desiste.
//!
//! Só a janela espera, e com limite: não há impasse.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateMutexExW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
};

/// Nomes dos dois mutexes (outros nos testes, para não esbarrar num FrameTune
/// aberto).
pub struct Nomes<'a> {
    /// Há janela aberta, em qualquer sessão.
    pub janela: &'a str,
    /// Há um `--aplicar` rodando.
    pub aplicar: &'a str,
}

pub const NOMES: Nomes<'static> = Nomes {
    janela: r"Global\FrameTune.JanelaAberta",
    aplicar: r"Global\FrameTune.Aplicando",
};

/// Quanto a janela espera um `--aplicar` terminar antes de seguir assim mesmo.
pub const ESPERA_APLICAR: Duration = Duration::from_secs(10);

/// Por que o `--aplicar` não roda agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adiado {
    JanelaAberta,
    /// Não deu para publicar o mutex dele (código do Windows).
    Mutex(u32),
}

/// Um mutex mantido vivo enquanto o valor existir.
pub struct Trava(HANDLE);

impl Drop for Trava {
    fn drop(&mut self) {
        // SAFETY: handle válido devolvido por CreateMutexExW e fechado só aqui.
        unsafe { CloseHandle(self.0) };
    }
}

fn largo(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Cria o mutex, ou abre o que já existe, e o segura. Pede só `SYNCHRONIZE`:
/// basta para mantê-lo vivo, e é o que um administrador tem sobre um criado
/// pelo SYSTEM.
pub fn publicar(nome: &str) -> Result<Trava, u32> {
    let nome = largo(nome);
    // SAFETY: atributos nulos (padrão), sem posse inicial, nome UTF-16
    // terminado em zero e vivo durante a chamada.
    let h = unsafe {
        CreateMutexExW(
            std::ptr::null(),
            nome.as_ptr(),
            0,
            SYNCHRONIZATION_SYNCHRONIZE,
        )
    };
    if h.is_null() {
        // SAFETY: sem argumentos; lê o erro da chamada acima nesta thread.
        return Err(unsafe { GetLastError() });
    }
    Ok(Trava(h))
}

/// Alguém segura o mutex? Acesso negado também quer dizer que ele existe.
fn existe(nome: &str) -> bool {
    let nome = largo(nome);
    // SAFETY: nome UTF-16 terminado em zero, vivo durante a chamada.
    let h = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, nome.as_ptr()) };
    if !h.is_null() {
        drop(Trava(h));
        return true;
    }
    // SAFETY: sem argumentos; lê o erro da chamada acima nesta thread.
    unsafe { GetLastError() == ERROR_ACCESS_DENIED }
}

/// Espera o mutex sumir, por no máximo `limite`. `false` = continuava lá.
pub fn esperar_sumir(nome: &str, limite: Duration) -> bool {
    let inicio = Instant::now();
    while existe(nome) {
        if inicio.elapsed() >= limite {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Lado do `--aplicar`: sem janela aberta, roda `aplicar` segurando o mutex
/// dele. Com janela aberta, `aplicar` nem é chamado.
pub fn na_vez_do_aplicar<T>(nomes: &Nomes, aplicar: impl FnOnce() -> T) -> Result<T, Adiado> {
    // Publica antes de conferir (ver o topo do módulo).
    let _aplicando = publicar(nomes.aplicar).map_err(Adiado::Mutex)?;
    if existe(nomes.janela) {
        return Err(Adiado::JanelaAberta);
    }
    Ok(aplicar())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nome(qual: &str) -> String {
        format!(r"Global\FrameTune.Teste.{}.{qual}", std::process::id())
    }

    #[test]
    fn o_aplicar_segura_o_segundo_mutex_enquanto_roda() {
        let (janela, aplicar) = (nome("segura.janela"), nome("segura.aplicar"));
        let nomes = Nomes {
            janela: &janela,
            aplicar: &aplicar,
        };
        assert!(!existe(&aplicar));
        assert_eq!(na_vez_do_aplicar(&nomes, || existe(&aplicar)), Ok(true));
        assert!(!existe(&aplicar));
    }

    #[test]
    fn a_janela_espera_o_aplicar_so_ate_o_limite() {
        let nome = nome("espera");
        let preso = publicar(&nome).unwrap();

        let limite = Duration::from_millis(300);
        let inicio = Instant::now();
        assert!(!esperar_sumir(&nome, limite));
        assert!(inicio.elapsed() >= limite);

        // Solto no meio da espera: ela termina antes do limite.
        let espera = std::thread::spawn(move || esperar_sumir(&nome, Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(200));
        drop(preso);
        assert!(espera.join().unwrap());
    }
}

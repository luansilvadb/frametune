//! Instância única da janela: abrir o FrameTune de novo traz a janela que já
//! está aberta para frente, sem UAC e sem janela nova.
//!
//! A trava é um mutex nomeado na sessão (`Local\`): outra conta do Windows
//! logada ao mesmo tempo tem a própria janela. Quem segura o mutex é a
//! instância elevada (a que mostra a janela); ele some quando ela fecha.
//! Esta trava é só da instância única, e os modos sem janela não a usam: a
//! janela e o `--aplicar`, que roda na sessão 0, se entendem por
//! [`nv_tuner::exclusao`].

use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

const NOME_MUTEX: &str = "Local\\FrameTune.Janela";
/// Classe das janelas do GPUI no Windows.
const CLASSE_JANELA: &str = "Zed::Window";

fn largo(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Trava da janela, presa enquanto o valor existir.
pub struct Trava(HANDLE);

impl Drop for Trava {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle válido devolvido por CreateMutexW e fechado só aqui.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Já existe uma janela do FrameTune nesta sessão? Só consulta, não trava:
/// usado antes de pedir administrador, para não mostrar UAC à toa.
pub fn ja_aberta() -> bool {
    let nome = largo(NOME_MUTEX);
    // SAFETY: nome UTF-16 terminado em zero, vivo durante a chamada.
    let h = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, nome.as_ptr()) };
    if !h.is_null() {
        // SAFETY: handle válido devolvido acima.
        unsafe { CloseHandle(h) };
        return true;
    }
    // O mutex da instância elevada nega acesso a quem não é elevado: negar
    // acesso também quer dizer que ele existe.
    // SAFETY: sem argumentos; lê o erro da chamada acima nesta thread.
    unsafe { GetLastError() == ERROR_ACCESS_DENIED }
}

/// Prende a trava. `None` se outra instância já a tem.
pub fn travar() -> Option<Trava> {
    let nome = largo(NOME_MUTEX);
    // SAFETY: atributos nulos (padrão), sem posse inicial, nome UTF-16
    // terminado em zero e vivo durante a chamada.
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, nome.as_ptr()) };
    // SAFETY: sem argumentos; lê o erro da chamada acima nesta thread.
    let erro = unsafe { GetLastError() };
    if h.is_null() {
        // Sem acesso: existe e é de outra instância. Outro erro: segue sem
        // trava, para nunca impedir o app de abrir.
        return (erro != ERROR_ACCESS_DENIED).then_some(Trava(std::ptr::null_mut()));
    }
    let trava = Trava(h);
    (erro != ERROR_ALREADY_EXISTS).then_some(trava)
}

/// Traz a janela aberta para frente (restaura se estiver minimizada).
/// Espera um pouco se ela ainda está sendo criada; se não achar, desiste
/// calado.
pub fn focar_existente() {
    let classe = largo(CLASSE_JANELA);
    let titulo = largo(crate::janela::TITULO_JANELA);
    for _ in 0..30 {
        // SAFETY: strings UTF-16 terminadas em zero, vivas durante a chamada.
        let hwnd = unsafe { FindWindowW(classe.as_ptr(), titulo.as_ptr()) };
        if !hwnd.is_null() {
            // SAFETY: hwnd veio de FindWindowW; as funções aceitam janelas
            // de outro processo e só falham se ela sumir no meio.
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

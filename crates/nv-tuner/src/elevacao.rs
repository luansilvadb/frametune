//! Elevação: o app só grava no driver e em `%ProgramData%` como
//! administrador. O manifesto do GPUI é `asInvoker`, então a janela se reabre
//! com "Executar como administrador" quando precisa.

use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn largo(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// O processo atual tem token de administrador (elevado).
pub fn administrador() -> bool {
    // SAFETY: sem argumentos; só consulta o token do processo atual.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Abre este executável de novo com o verbo `runas` (UAC).
pub fn reabrir_como_administrador() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = largo(&exe.to_string_lossy());
    let verbo = largo("runas");
    // SAFETY: strings UTF-16 terminadas em zero, vivas durante a chamada;
    // janela pai, parâmetros e pasta nulos são aceitos pela API.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verbo.as_ptr(),
            exe.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Valores acima de 32 indicam sucesso.
    if r as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "não foi possível abrir como administrador ({})",
            r as isize
        ))
    }
}

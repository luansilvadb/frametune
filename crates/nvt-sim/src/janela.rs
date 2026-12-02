//! Janela sem borda em tela cheia (ou 1280×720), comum a todas as APIs.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn erro(contexto: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

pub struct Janela {
    pub hwnd: HWND,
    pub largura: u32,
    pub altura: u32,
}

extern "system" fn proc_janela(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: chamadas Win32 com os argumentos recebidos do próprio Windows.
    unsafe {
        match msg {
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            // Consome a entrada como um jogo (raw input), para o Windows e o
            // PresentMon associarem o movimento ao quadro seguinte.
            WM_INPUT => {
                let mut tamanho = 0u32;
                let cab = std::mem::size_of::<RAWINPUTHEADER>() as u32;
                let h = HRAWINPUT(lp.0 as *mut _);
                GetRawInputData(h, RID_INPUT, None, &mut tamanho, cab);
                let mut buf = vec![0u8; tamanho as usize];
                GetRawInputData(
                    h,
                    RID_INPUT,
                    Some(buf.as_mut_ptr() as *mut _),
                    &mut tamanho,
                    cab,
                );
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // O toque sintético em Alt (veja `trazer_para_frente`) abriria o
            // modo de menu da janela, um loop modal que trava o desenho.
            WM_SYSCOMMAND if (wp.0 & 0xFFF0) == SC_KEYMENU as usize => LRESULT(0),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Janela sem borda do tamanho da tela (ou 1280×720 com `janela`).
pub fn criar_janela(janela: bool) -> Result<Janela, String> {
    // SAFETY: registro e criação de janela com estruturas preenchidas aqui.
    unsafe {
        let instancia = GetModuleHandleW(None).map_err(erro("GetModuleHandleW"))?;
        let classe = WNDCLASSW {
            lpfnWndProc: Some(proc_janela),
            hInstance: instancia.into(),
            lpszClassName: w!("nvt-sim"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&classe);
        let (estilo, x, y, largura, altura) = if janela {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            };
            let _ = AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, false);
            (
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
            )
        } else {
            (
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            )
        };
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("nvt-sim"),
            w!("nvt-sim"),
            estilo,
            x,
            y,
            largura,
            altura,
            None,
            None,
            instancia,
            None,
        )
        .map_err(erro("CreateWindowExW"))?;
        trazer_para_frente(hwnd, !janela);
        let mut cliente = RECT::default();
        GetClientRect(hwnd, &mut cliente).map_err(erro("GetClientRect"))?;
        // Mouse (página 1, uso 2) em raw input, como nos jogos.
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        RegisterRawInputDevices(&[mouse], std::mem::size_of::<RAWINPUTDEVICE>() as u32)
            .map_err(erro("RegisterRawInputDevices"))?;
        // Cursor no centro da janela.
        let mut centro = windows::Win32::Foundation::POINT {
            x: (cliente.right - cliente.left) / 2,
            y: (cliente.bottom - cliente.top) / 2,
        };
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut centro);
        let _ = SetCursorPos(centro.x, centro.y);
        Ok(Janela {
            hwnd,
            largura: (cliente.right - cliente.left).max(1) as u32,
            altura: (cliente.bottom - cliente.top).max(1) as u32,
        })
    }
}

/// Põe a janela em primeiro plano. Sem isso o Windows compõe a imagem (sem
/// flip independente nem tearing) e a entrada não é atribuída a ela.
///
/// O Windows só deixa um processo tomar o foco se ele recebeu a última
/// entrada: um toque sintético na tecla Alt cumpre essa condição.
pub fn trazer_para_frente(hwnd: HWND, tela_cheia: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        SetFocus, VK_MENU,
    };
    let tecla = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_MENU,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: janela criada por esta thread; INPUTs válidos.
    unsafe {
        SendInput(
            &[tecla(KEYBD_EVENT_FLAGS(0)), tecla(KEYEVENTF_KEYUP)],
            std::mem::size_of::<INPUT>() as i32,
        );
        if tela_cheia {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                SWP_SHOWWINDOW,
            );
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
}

/// A janela está em primeiro plano?
pub fn em_primeiro_plano(hwnd: HWND) -> bool {
    // SAFETY: só lê o handle da janela em primeiro plano.
    unsafe { GetForegroundWindow() == hwnd }
}

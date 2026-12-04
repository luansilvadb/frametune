//! Janela e backend por API, primeiro plano e amostra de primeiro plano.
//!
//! - DX12: sem borda em tela cheia (`BorderlessFullscreen`); a tela cheia
//!   exclusiva do wgpu-hal DX12 falha no `CreateSwapChain` (spike).
//! - Vulkan: tela cheia exclusiva no modo atual do monitor (o sem borda é
//!   composto pelo DWM e não serve como carga).
//! - `--janela`: 1280×720 com borda, nas duas APIs.
//!
//! Sempre `PresentMode::Immediate` (sem V-Sync, com tearing) e a latência
//! máxima de quadros do `--latencia`. O modo efetivo só o PresentMon mostra.

use std::num::NonZero;
use std::sync::atomic::Ordering;

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::render::settings::Backends;
use bevy::window::{
    MonitorSelection, PresentMode, PrimaryWindow, RawHandleWrapper, VideoModeSelection, WindowMode,
    WindowResolution,
};
use nvt_cena::{Api, Opcoes};
use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, SetFocus, VK_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow,
    SetWindowPos,
};

use crate::fases::{Etapa, Sessao};
use crate::registro::{Comum, qpc};

/// Tamanho da janela com `--janela`.
pub const JANELA: (u32, u32) = (1280, 720);
/// Título da janela.
pub const TITULO: &str = "nvt-bevy";
/// Modo de apresentação pedido ao wgpu (vai para o resumo).
pub const PRESENT_MODE: PresentMode = PresentMode::Immediate;

/// Modo da janela para as opções.
pub fn modo(o: &Opcoes) -> WindowMode {
    match (o.janela, o.api) {
        (true, _) => WindowMode::Windowed,
        (false, Api::Dx12) => WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
        (false, Api::Vulkan) => {
            WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current)
        }
    }
}

/// Nome do modo no resumo (`janela`).
pub fn nome_do_modo(o: &Opcoes) -> &'static str {
    match modo(o) {
        WindowMode::Windowed => "janela",
        WindowMode::BorderlessFullscreen(_) => "sem-borda",
        WindowMode::Fullscreen(..) => "exclusiva",
    }
}

/// A janela principal.
pub fn janela(o: &Opcoes) -> Window {
    Window {
        title: TITULO.into(),
        name: Some(TITULO.into()),
        mode: modo(o),
        resolution: WindowResolution::new(JANELA.0, JANELA.1).with_scale_factor_override(1.0),
        present_mode: PRESENT_MODE,
        desired_maximum_frame_latency: NonZero::new(o.latencia),
        resizable: false,
        ..default()
    }
}

/// Backend do wgpu para a API.
pub fn backends(api: Api) -> Backends {
    match api {
        Api::Dx12 => Backends::DX12,
        Api::Vulkan => Backends::VULKAN,
    }
}

/// HWND da janela.
fn hwnd(janela: &RawHandleWrapper) -> Option<HWND> {
    match janela.get_window_handle() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
        _ => None,
    }
}

/// A janela está em primeiro plano?
fn em_primeiro_plano(hwnd: HWND) -> bool {
    // SAFETY: só lê o handle da janela em primeiro plano.
    unsafe { GetForegroundWindow() == hwnd }
}

/// Põe a janela em primeiro plano (como o `nvt-sim`). Sem isso o Windows
/// compõe a imagem (sem flip independente nem tearing) e a entrada não é
/// atribuída a ela.
///
/// O Windows só deixa um processo tomar o foco se ele recebeu a última
/// entrada: um toque sintético na tecla Alt cumpre essa condição (só quando
/// a janela não está na frente, para o Alt não chegar a ela).
fn trazer_para_frente(hwnd: HWND, tela_cheia: bool) {
    let tecla = |flags| INPUT {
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
    // SAFETY: janela criada por esta thread (sistema na thread principal);
    // INPUTs válidos e do tamanho informado.
    unsafe {
        if tela_cheia {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
        if !em_primeiro_plano(hwnd) {
            let teclas = [tecla(0), tecla(KEYEVENTF_KEYUP)];
            SendInput(
                teclas.len() as u32,
                teclas.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
    }
}

/// Primeiro plano: traz a janela para a frente quando ela já apresentou o
/// primeiro quadro e depois da troca de modo (fim do preparo); durante a
/// medição, amostra 1×/s se a janela está na frente (e a traz de volta se
/// não está).
///
/// Antes do primeiro present não: mexer na janela antes de a swap chain
/// existir faz o `CreateSwapChain` do DX12 sem borda falhar
/// (`DXGI_ERROR_INVALID_CALL`).
pub fn primeiro_plano(
    _thread_principal: NonSendMarker,
    janelas: Query<&RawHandleWrapper, With<PrimaryWindow>>,
    comum: Res<Comum>,
    mut sessao: ResMut<Sessao>,
    mut vista: Local<bool>,
) {
    let Some(h) = janelas.iter().next().and_then(hwnd) else {
        return;
    };
    let tela_cheia = !sessao.opcoes.janela;
    if !*vista && comum.ultimo_present.load(Ordering::Acquire) != 0 {
        *vista = true;
        sessao.trazer = true;
    }
    if std::mem::take(&mut sessao.trazer) {
        trazer_para_frente(h, tela_cheia);
    }
    if sessao.etapa == Etapa::Medindo {
        let agora = qpc();
        if agora >= sessao.proxima_amostra {
            sessao.amostras_frente.1 += 1;
            if em_primeiro_plano(h) {
                sessao.amostras_frente.0 += 1;
            } else {
                trazer_para_frente(h, tela_cheia);
            }
            sessao.proxima_amostra = agora + sessao.freq;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn com(args: &[&str]) -> Opcoes {
        nvt_cena::opcoes(args.iter().copied()).unwrap()
    }

    #[test]
    fn modo_por_api() {
        let dx12 = com(&["--api", "dx12"]);
        assert_eq!(
            janela(&dx12).mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        );
        assert_eq!(nome_do_modo(&dx12), "sem-borda");
        let vulkan = com(&["--api", "vulkan"]);
        assert_eq!(
            janela(&vulkan).mode,
            WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current)
        );
        assert_eq!(nome_do_modo(&vulkan), "exclusiva");
        for api in ["dx12", "vulkan"] {
            let o = com(&["--api", api, "--janela", "--latencia", "1"]);
            let j = janela(&o);
            assert_eq!(j.mode, WindowMode::Windowed);
            assert_eq!(nome_do_modo(&o), "janela");
            assert_eq!(
                (
                    j.resolution.physical_width(),
                    j.resolution.physical_height()
                ),
                JANELA
            );
            assert!(j.decorations);
        }
        for (args, latencia) in [(&["--latencia", "1"][..], 1), (&[], 2), (&["--janela"], 2)] {
            let j = janela(&com(args));
            assert_eq!(j.present_mode, PresentMode::Immediate);
            assert_eq!(j.desired_maximum_frame_latency, NonZero::new(latencia));
        }
    }

    #[test]
    fn backend_por_api() {
        assert_eq!(backends(Api::Dx12), Backends::DX12);
        assert_eq!(backends(Api::Vulkan), Backends::VULKAN);
    }
}

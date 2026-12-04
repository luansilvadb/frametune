//! Tela do monitor principal, só leitura: Hz e resolução atuais
//! (`EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`) e o maior Hz anunciado na
//! resolução atual. O medidor não aplica Hz nem formato de cor; refresh e VRR
//! da NVAPI ficam nas capacidades.

use serde::Serialize;
use windows_sys::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DM_INTERLACED, ENUM_CURRENT_SETTINGS,
    EnumDisplayDevicesW, EnumDisplaySettingsW,
};

/// Modo atual do monitor principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Tela {
    pub hz: u32,
    /// Maior Hz anunciado na resolução atual; `None` se a lista não veio.
    pub hz_max: Option<u32>,
    pub largura: u32,
    pub altura: u32,
}

impl Tela {
    /// Hz atual abaixo do máximo (o medidor avisa no início).
    pub fn abaixo_do_maximo(&self) -> bool {
        self.hz_max.is_some_and(|m| self.hz < m)
    }
}

/// Limite de modos lidos (proteção contra uma lista sem fim).
const MAX_MODOS: u32 = 4096;

/// Lê o modo atual e o maior Hz do monitor principal. Só lê.
pub fn tela() -> Result<Tela, String> {
    let nome = primario().ok_or("monitor principal não encontrado")?;
    let atual = modo(&nome, ENUM_CURRENT_SETTINGS).ok_or("modo de vídeo atual ilegível")?;
    let modos: Vec<DEVMODEW> = (0..MAX_MODOS).map_while(|i| modo(&nome, i)).collect();
    de_devmode(&atual, &modos)
}

/// Parte pura: o modo atual e a lista de modos viram [`Tela`]. Hz 0 ou 1 é o
/// "padrão do hardware" do Windows: desconhecido.
pub(crate) fn de_devmode(atual: &DEVMODEW, modos: &[DEVMODEW]) -> Result<Tela, String> {
    let hz = atual.dmDisplayFrequency;
    if hz <= 1 {
        return Err("taxa de atualização atual desconhecida".into());
    }
    if atual.dmPelsWidth == 0 || atual.dmPelsHeight == 0 {
        return Err("resolução atual desconhecida".into());
    }
    let hz_max = modos
        .iter()
        .filter(|m| {
            m.dmPelsWidth == atual.dmPelsWidth
                && m.dmPelsHeight == atual.dmPelsHeight
                && m.dmBitsPerPel == atual.dmBitsPerPel
                && !entrelacado(m)
                && m.dmDisplayFrequency > 1
        })
        .map(|m| m.dmDisplayFrequency)
        .max()
        .map(|m| m.max(hz));
    Ok(Tela {
        hz,
        hz_max,
        largura: atual.dmPelsWidth,
        altura: atual.dmPelsHeight,
    })
}

fn entrelacado(m: &DEVMODEW) -> bool {
    // SAFETY: para monitores o campo da união é `dmDisplayFlags` (u32, sempre
    // inicializado: a estrutura vem zerada e o Windows a preenche).
    unsafe { m.Anonymous2.dmDisplayFlags & DM_INTERLACED != 0 }
}

fn devmode() -> DEVMODEW {
    DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    }
}

/// Nome do dispositivo de vídeo primário (`\\.\DISPLAYn`), terminado em zero.
fn primario() -> Option<[u16; 32]> {
    for i in 0..64 {
        let mut d = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: estrutura com `cb` preenchido; dispositivo nulo = adaptadores.
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) } == 0 {
            return None;
        }
        if d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
            return Some(d.DeviceName);
        }
    }
    None
}

/// Modo `i` (ou o atual, com `ENUM_CURRENT_SETTINGS`).
fn modo(nome: &[u16; 32], i: u32) -> Option<DEVMODEW> {
    let mut m = devmode();
    // SAFETY: nome terminado em zero (vem do Windows); `dmSize` preenchido.
    (unsafe { EnumDisplaySettingsW(nome.as_ptr(), i, &mut m) } != 0).then_some(m)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn modo(largura: u32, altura: u32, hz: u32) -> DEVMODEW {
        let mut m = devmode();
        m.dmPelsWidth = largura;
        m.dmPelsHeight = altura;
        m.dmBitsPerPel = 32;
        m.dmDisplayFrequency = hz;
        m
    }

    #[test]
    fn hz_inteiro() {
        let atual = modo(1920, 1080, 240);
        let modos = [
            modo(1920, 1080, 60),
            modo(1920, 1080, 144),
            modo(1920, 1080, 240),
            // Outra resolução não conta para o máximo.
            modo(1280, 720, 360),
        ];
        let t = de_devmode(&atual, &modos).unwrap();
        assert_eq!(
            t,
            Tela {
                hz: 240,
                hz_max: Some(240),
                largura: 1920,
                altura: 1080
            }
        );
        assert!(!t.abaixo_do_maximo());

        let t = de_devmode(&modo(1920, 1080, 144), &modos).unwrap();
        assert_eq!((t.hz, t.hz_max), (144, Some(240)));
        assert!(t.abaixo_do_maximo());

        // Modo entrelaçado não conta.
        let mut entrelacado = modo(1920, 1080, 300);
        entrelacado.Anonymous2.dmDisplayFlags = DM_INTERLACED;
        let t = de_devmode(&atual, &[entrelacado, modo(1920, 1080, 240)]).unwrap();
        assert_eq!(t.hz_max, Some(240));
        assert_eq!(de_devmode(&atual, &[entrelacado]).unwrap().hz_max, None);

        // Sem lista: máximo desconhecido.
        assert_eq!(de_devmode(&atual, &[]).unwrap().hz_max, None);

        // 0 e 1 = padrão do hardware: desconhecido.
        assert!(de_devmode(&modo(1920, 1080, 1), &modos).is_err());
        assert!(de_devmode(&modo(1920, 1080, 0), &modos).is_err());
        assert!(de_devmode(&modo(0, 0, 60), &modos).is_err());
    }
}

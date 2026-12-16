//! Há placa de vídeo NVIDIA neste PC? Só leitura.
//!
//! Pela árvore de dispositivos do Windows (SetupAPI), que lista o hardware
//! presente com ou sem driver. DXGI, D3DKMT e NVAPI dependem de um driver, e
//! uma placa NVIDIA sem o dela passaria por ausente.

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA, SPDRP_COMPATIBLEIDS,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceRegistryPropertyW,
};
use windows_sys::Win32::Foundation::{ERROR_INVALID_DATA, ERROR_NO_MORE_ITEMS, GetLastError};

/// Começo do ID compatível de uma placa de vídeo da NVIDIA: fabricante `10DE`,
/// classe PCI `03` (vídeo). O som e o USB da própria placa, e os chipsets
/// antigos da marca, são de outras classes.
const VIDEO_NVIDIA: &str = r"PCI\VEN_10DE&CC_03";

/// `ids` é o REG_MULTI_SZ dos IDs compatíveis de um dispositivo.
fn eh_video_nvidia(ids: &[u16]) -> bool {
    String::from_utf16_lossy(ids)
        .split('\0')
        .any(|id| id.to_ascii_uppercase().starts_with(VIDEO_NVIDIA))
}

/// Há uma placa de vídeo NVIDIA presente? Erro = não deu para saber.
pub fn nvidia_presente() -> Result<bool, String> {
    algum_pci(eh_video_nvidia)
}

/// Algum dispositivo PCI presente tem os IDs compatíveis que `serve` aceita?
fn algum_pci(serve: impl Fn(&[u16]) -> bool) -> Result<bool, String> {
    let pci: Vec<u16> = "PCI\0".encode_utf16().collect();
    // SAFETY: `pci` é UTF-16 terminado em zero; classe e janela nulas são
    // aceitas com `DIGCF_ALLCLASSES`.
    let lista = unsafe {
        SetupDiGetClassDevsW(
            std::ptr::null(),
            pci.as_ptr(),
            std::ptr::null_mut(),
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        )
    };
    // INVALID_HANDLE_VALUE.
    if lista == -1 {
        // SAFETY: lê o erro da chamada anterior, nesta thread.
        let e = unsafe { GetLastError() };
        return Err(format!("lista de dispositivos indisponível (erro {e})"));
    }
    let achou = procurar(lista, serve);
    // SAFETY: `lista` veio de `SetupDiGetClassDevsW` e é fechada uma vez.
    unsafe { SetupDiDestroyDeviceInfoList(lista) };
    achou
}

/// Percorre os dispositivos PCI de `lista` (um `HDEVINFO` aberto).
fn procurar(lista: isize, serve: impl Fn(&[u16]) -> bool) -> Result<bool, String> {
    for i in 0.. {
        let mut dispositivo = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: `lista` está aberta e `dispositivo` tem `cbSize` preenchido.
        if unsafe { SetupDiEnumDeviceInfo(lista, i, &mut dispositivo) } == 0 {
            // SAFETY: lê o erro da chamada anterior, nesta thread.
            match unsafe { GetLastError() } {
                ERROR_NO_MORE_ITEMS => break,
                e => return Err(format!("leitura dos dispositivos falhou (erro {e})")),
            }
        }
        let mut ids = [0u16; 2048];
        // SAFETY: `ids` é gravável e o tamanho passado, em bytes, é o dele.
        let leu = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                lista,
                &dispositivo,
                SPDRP_COMPATIBLEIDS,
                std::ptr::null_mut(),
                ids.as_mut_ptr().cast(),
                size_of_val(&ids) as u32,
                std::ptr::null_mut(),
            )
        };
        if leu == 0 {
            // SAFETY: lê o erro da chamada anterior, nesta thread.
            match unsafe { GetLastError() } {
                // O dispositivo não tem IDs compatíveis.
                ERROR_INVALID_DATA => continue,
                e => return Err(format!("leitura de um dispositivo falhou (erro {e})")),
            }
        }
        if serve(&ids) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ids(lista: &[&str]) -> Vec<u16> {
        lista
            .iter()
            .flat_map(|s| s.encode_utf16().chain([0]))
            .chain([0])
            .collect()
    }

    #[test]
    fn so_o_video_da_nvidia_conta() {
        assert!(eh_video_nvidia(&ids(&[
            r"PCI\VEN_10DE&DEV_1F06&REV_A1",
            r"PCI\VEN_10DE&CC_030000",
        ])));
        // Placa sem tela própria (notebook híbrido): classe 0302.
        assert!(eh_video_nvidia(&ids(&[r"pci\ven_10de&cc_0302"])));
        // Som HDMI da placa NVIDIA, e vídeo de outro fabricante.
        assert!(!eh_video_nvidia(&ids(&[r"PCI\VEN_10DE&CC_040300"])));
        assert!(!eh_video_nvidia(&ids(&[
            r"PCI\VEN_1002&CC_030000",
            r"PCI\CC_0300",
        ])));
        assert!(!eh_video_nvidia(&ids(&[])));
    }

    #[test]
    #[ignore = "lê o hardware desta máquina"]
    fn le_esta_maquina() {
        println!("{:?}", nvidia_presente());
        // Sem achar nada, percorre todos os dispositivos: nenhum pode dar erro.
        assert_eq!(algum_pci(|_| false), Ok(false));
    }
}

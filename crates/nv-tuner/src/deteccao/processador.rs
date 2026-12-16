//! Processador: nome e número de núcleos físicos. Só leitura.

use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

/// O processador deste PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processador {
    /// Ex.: "AMD Ryzen 9 7950X3D 16-Core Processor".
    pub nome: String,
    /// Núcleos físicos ativos (os desligados na BIOS não contam).
    pub nucleos: u32,
}

impl Processador {
    /// AMD X3D de dois CCDs: nome AMD com "X3D" e mais de 8 núcleos. Um CCD
    /// Zen 3, 4 ou 5 tem no máximo 8, então mais que isso são pelo menos dois
    /// (7900X3D, 7950X3D, 9900X3D, 9950X3D, 7945HX3D e parentes). Os X3D de
    /// um CCD (5800X3D, 7800X3D, 9800X3D) ficam de fora, e um X3D de dois CCDs
    /// com um deles desligado na BIOS também.
    pub fn x3d_de_dois_ccds(&self) -> bool {
        let nome = self.nome.to_ascii_uppercase();
        nome.contains("AMD") && nome.contains("X3D") && self.nucleos > 8
    }
}

/// Lê o processador; `None` = não deu para saber.
pub fn ler() -> Option<Processador> {
    let nome: String = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .ok()?
        .get_value("ProcessorNameString")
        .ok()?;
    Some(Processador {
        nome: nome.trim().to_owned(),
        nucleos: nucleos_fisicos()?,
    })
}

/// Quantos núcleos físicos o Windows vê, em todos os grupos.
fn nucleos_fisicos() -> Option<u32> {
    let mut tamanho = 0u32;
    // SAFETY: com buffer nulo a chamada só informa o tamanho necessário.
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut tamanho);
    }
    if tamanho == 0 {
        return None;
    }
    // `u64` para o buffer sair alinhado como as estruturas.
    let mut buffer = vec![0u64; (tamanho as usize).div_ceil(8)];
    // SAFETY: `buffer` tem pelo menos `tamanho` bytes graváveis.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr().cast(),
            &mut tamanho,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: a chamada preencheu `tamanho` bytes, que cabem em `buffer`.
    let bytes =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), tamanho as usize) };
    contar(bytes)
}

/// Um registro por núcleo, cada um começando por tipo (`u32`) e tamanho
/// (`u32`).
fn contar(mut bytes: &[u8]) -> Option<u32> {
    let mut n = 0;
    while !bytes.is_empty() {
        let tamanho = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        if tamanho < 8 {
            return None;
        }
        bytes = bytes.get(tamanho..)?;
        n += 1;
    }
    (n > 0).then_some(n)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cpu(nome: &str, nucleos: u32) -> Processador {
        Processador {
            nome: nome.into(),
            nucleos,
        }
    }

    #[test]
    fn so_x3d_de_dois_ccds() {
        for (nome, n) in [
            ("AMD Ryzen 9 7900X3D 12-Core Processor", 12),
            ("AMD Ryzen 9 7950X3D 16-Core Processor", 16),
            ("AMD Ryzen 9 9900X3D 12-Core Processor", 12),
            ("AMD Ryzen 9 9950X3D 16-Core Processor", 16),
            ("AMD Ryzen 9 7945HX3D with Radeon Graphics", 16),
        ] {
            assert!(cpu(nome, n).x3d_de_dois_ccds(), "{nome}");
        }
        for (nome, n) in [
            ("AMD Ryzen 7 5800X3D 8-Core Processor", 8),
            ("AMD Ryzen 7 9800X3D 8-Core Processor", 8),
            ("AMD Ryzen 5 7600X3D 6-Core Processor", 6),
            // Segundo CCD desligado na BIOS.
            ("AMD Ryzen 9 7950X3D 16-Core Processor", 8),
            ("AMD Ryzen 9 5900X 12-Core Processor", 12),
            ("Intel(R) Core(TM) i9-14900K", 24),
        ] {
            assert!(!cpu(nome, n).x3d_de_dois_ccds(), "{nome} {n}");
        }
    }

    #[test]
    fn conta_um_registro_por_nucleo() {
        let registro = |n: u32| {
            let mut v = vec![0u8; n as usize];
            v[4..8].copy_from_slice(&n.to_le_bytes());
            v
        };
        assert_eq!(contar(&[registro(48), registro(48)].concat()), Some(2));
        assert_eq!(contar(&[]), None);
        // Tamanho impossível ou maior que o buffer.
        assert_eq!(contar(&[0; 8]), None);
        assert_eq!(contar(&registro(48)[..40]), None);
    }

    #[test]
    #[ignore = "lê o hardware desta máquina"]
    fn le_esta_maquina() {
        let p = ler();
        println!("{p:?} {:?}", p.as_ref().map(Processador::x3d_de_dois_ccds));
    }
}

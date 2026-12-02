//! Compilação da cena HLSL para DXBC (D3D11 e D3D12), com cache em disco.

use std::ffi::CString;
use std::path::Path;

use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob};
use windows::core::PCSTR;

use crate::comum::fnv1a;

const FONTE: &str = include_str!("cena.hlsl");

/// DXBC de um shader, do cache em disco ou compilado agora.
pub fn dxbc(pasta: &str, entrada: &str, alvo: &str, variante: u32) -> Result<Vec<u8>, String> {
    let chave = fnv1a(format!("{FONTE}|{entrada}|{alvo}|{variante}").as_bytes());
    let caminho = Path::new(pasta).join(format!("{chave:016x}.dxbc"));
    if let Ok(b) = std::fs::read(&caminho) {
        return Ok(b);
    }
    let nome = CString::new("VARIANTE").expect("sem zero");
    let valor = CString::new(variante.to_string()).expect("sem zero");
    let macros = [
        D3D_SHADER_MACRO {
            Name: PCSTR(nome.as_ptr() as *const u8),
            Definition: PCSTR(valor.as_ptr() as *const u8),
        },
        D3D_SHADER_MACRO::default(),
    ];
    let entrada_c = CString::new(entrada).expect("sem zero");
    let alvo_c = CString::new(alvo).expect("sem zero");
    let mut codigo: Option<ID3DBlob> = None;
    let mut erros: Option<ID3DBlob> = None;
    // SAFETY: fonte e strings terminadas em zero vivas durante a chamada.
    let r = unsafe {
        D3DCompile(
            FONTE.as_ptr() as *const _,
            FONTE.len(),
            PCSTR::null(),
            Some(macros.as_ptr()),
            None,
            PCSTR(entrada_c.as_ptr() as *const u8),
            PCSTR(alvo_c.as_ptr() as *const u8),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut codigo,
            Some(&mut erros),
        )
    };
    if let Err(e) = r {
        let msg = erros
            .map(|b| blob(&b))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        return Err(format!("compilar {entrada}: {e} {msg}"));
    }
    let b = blob(&codigo.ok_or("compilador sem código")?);
    let _ = std::fs::create_dir_all(pasta);
    let _ = std::fs::write(&caminho, &b);
    Ok(b)
}

pub fn blob(b: &ID3DBlob) -> Vec<u8> {
    // SAFETY: ponteiro e tamanho do próprio blob, vivo durante a cópia.
    unsafe {
        std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()
    }
}

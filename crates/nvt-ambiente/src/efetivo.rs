//! O que está **de fato** ligado neste boot, só leitura. Ajuste que pede
//! reinício não vale ao gravar: o registro diz o que foi pedido, e só o estado
//! efetivo diz se pegou (um bloqueio de firmware ou de política ignora o
//! registro).
//!
//! - VBS, HVCI e Credential Guard: `Win32_DeviceGuard`.
//! - Mitigações de CPU: `NtQuerySystemInformation` 201 (Spectre v2) e 196
//!   (Meltdown), as mesmas do módulo `SpeculationControl` da Microsoft.
//! - HAGS: capacidades WDDM 2.7 do adaptador (`D3DKMTQueryAdapterInfo`).

use std::process::Command;

use nv_tuner::motor::sistema::Sistema;
use nv_tuner::nucleo::catalogo::Raiz;
use serde::{Deserialize, Serialize};
use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO,
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, KMTQAITYPE_WDDM_2_7_CAPS,
};
use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

/// `SystemKernelVaShadowInformation`: bit 0 = proteção do Meltdown ligada.
const CLASSE_KVA_SHADOW: i32 = 196;
/// `SystemSpeculationControlInformation`: bit 0 = proteção do Spectre v2 ligada.
const CLASSE_ESPECULACAO: i32 = 201;

const DEVICE_GUARD: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard";
const HVCI: &str =
    r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";
const POLITICA: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeviceGuard";
const PREFETCH: &str =
    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters";

/// Estado efetivo dos ajustes que pedem reinício.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Efetivo {
    /// VBS rodando (não só configurado).
    pub vbs: bool,
    /// Integridade de memória rodando.
    pub hvci: bool,
    pub credential_guard: bool,
    /// Proteção do Spectre v2 ligada.
    pub spectre_v2: bool,
    /// Proteção do Meltdown ligada (AMD não precisa: sempre falso).
    pub kva_shadow: bool,
    /// Agendamento de GPU por hardware; `None` = a placa não suporta.
    pub hags: Option<bool>,
}

impl std::fmt::Display for Efetivo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let l = |b: bool| if b { "ligado" } else { "desligado" };
        write!(
            f,
            "VBS {} · HVCI {} · Credential Guard {} · Spectre v2 {} · Meltdown {} · HAGS {}",
            l(self.vbs),
            l(self.hvci),
            l(self.credential_guard),
            l(self.spectre_v2),
            l(self.kva_shadow),
            self.hags.map_or("sem suporte", l)
        )
    }
}

impl Efetivo {
    /// Lê este boot. Só lê; não precisa de administrador.
    pub fn ler() -> Result<Self, String> {
        let dg = powershell(
            r"Get-CimInstance -ClassName Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard | Select-Object VirtualizationBasedSecurityStatus, SecurityServicesRunning | ConvertTo-Json -Compress",
        )?;
        let (vbs, hvci, credential_guard) = device_guard(&dg)?;
        Ok(Self {
            vbs,
            hvci,
            credential_guard,
            spectre_v2: informacao(CLASSE_ESPECULACAO)? & 1 != 0,
            kva_shadow: informacao(CLASSE_KVA_SHADOW)? & 1 != 0,
            hags: hags(&capacidades_wddm27()?)?,
        })
    }
}

/// (VBS rodando, HVCI rodando, Credential Guard rodando) do JSON de
/// `Win32_DeviceGuard`.
fn device_guard(json: &str) -> Result<(bool, bool, bool), String> {
    let v: serde_json::Value = serde_json::from_str(json.trim())
        .map_err(|e| format!("resposta do Win32_DeviceGuard ilegível: {e}"))?;
    let status = v["VirtualizationBasedSecurityStatus"]
        .as_u64()
        .ok_or("Win32_DeviceGuard sem VirtualizationBasedSecurityStatus")?;
    let servicos: Vec<u64> = match &v["SecurityServicesRunning"] {
        serde_json::Value::Array(a) => a.iter().filter_map(serde_json::Value::as_u64).collect(),
        serde_json::Value::Number(n) => n.as_u64().into_iter().collect(),
        _ => return Err("Win32_DeviceGuard sem SecurityServicesRunning".into()),
    };
    Ok((status == 2, servicos.contains(&2), servicos.contains(&1)))
}

/// HAGS pelas capacidades de cada adaptador: bit 0 = suporta, bit 1 = ligado.
fn hags(capacidades: &[u32]) -> Result<Option<bool>, String> {
    let mut ligados = capacidades
        .iter()
        .filter(|c| **c & 1 != 0)
        .map(|c| c & 2 != 0);
    let Some(primeiro) = ligados.next() else {
        return Ok(None);
    };
    if ligados.any(|l| l != primeiro) {
        return Err("HAGS ligado em uma placa e desligado em outra".into());
    }
    Ok(Some(primeiro))
}

fn informacao(classe: i32) -> Result<u32, String> {
    let mut dados = [0u32; 2];
    let mut lidos = 0u32;
    let mut status = 0;
    // O Windows novo devolve 8 bytes na 201; os outros casos, 4.
    for bytes in [8u32, 4] {
        // SAFETY: `dados` tem 8 bytes graváveis e `bytes` nunca passa disso;
        // `lidos` é um u32 nosso. Os dois vivem até o fim da chamada.
        status = unsafe {
            NtQuerySystemInformation(classe, dados.as_mut_ptr().cast(), bytes, &mut lidos)
        };
        if status >= 0 {
            return Ok(dados[0]);
        }
    }
    Err(format!(
        "NtQuerySystemInformation({classe}) falhou: {status:#010x}"
    ))
}

/// Capacidades WDDM 2.7 de cada adaptador que as responde.
fn capacidades_wddm27() -> Result<Vec<u32>, String> {
    let mut pedido = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: 0,
        pAdapters: std::ptr::null_mut(),
    };
    // SAFETY: com `pAdapters` nulo a chamada só preenche `NumAdapters` (a
    // quantidade máxima), num struct nosso.
    let st = unsafe { D3DKMTEnumAdapters2(&mut pedido) };
    if st < 0 {
        return Err(format!("D3DKMTEnumAdapters2 falhou: {st:#010x}"));
    }
    let mut lista = vec![D3DKMT_ADAPTERINFO::default(); pedido.NumAdapters as usize];
    pedido.pAdapters = lista.as_mut_ptr();
    // SAFETY: `pAdapters` aponta para `NumAdapters` itens graváveis de
    // `lista`, que não é realocada enquanto a chamada roda.
    let st = unsafe { D3DKMTEnumAdapters2(&mut pedido) };
    if st < 0 {
        return Err(format!("D3DKMTEnumAdapters2 falhou: {st:#010x}"));
    }
    lista.truncate(pedido.NumAdapters as usize);
    let mut v = Vec::new();
    for a in &lista {
        let mut caps = 0u32;
        let mut consulta = D3DKMT_QUERYADAPTERINFO {
            hAdapter: a.hAdapter,
            Type: KMTQAITYPE_WDDM_2_7_CAPS,
            pPrivateDriverData: (&raw mut caps).cast(),
            PrivateDriverDataSize: size_of::<u32>() as u32,
        };
        // SAFETY: `hAdapter` veio da enumeração e só é fechado abaixo;
        // `pPrivateDriverData` aponta para os 4 bytes graváveis de `caps`
        // (D3DKMT_WDDM_2_7_CAPS é um u32 de bits).
        let st = unsafe { D3DKMTQueryAdapterInfo(&mut consulta) };
        if st >= 0 {
            v.push(caps);
        }
        let fechar = D3DKMT_CLOSEADAPTER {
            hAdapter: a.hAdapter,
        };
        // SAFETY: fecha uma vez o handle que a enumeração abriu para nós.
        unsafe { D3DKMTCloseAdapter(&fechar) };
    }
    Ok(v)
}

/// Roda um comando de leitura no PowerShell do Windows.
fn powershell(comando: &str) -> Result<String, String> {
    let raiz = std::env::var_os("SystemRoot").ok_or("SystemRoot ausente")?;
    let exe = std::path::Path::new(&raiz).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let saida = Command::new(exe)
        .args(["-NoProfile", "-NonInteractive", "-Command", comando])
        .output()
        .map_err(|e| format!("powershell: {e}"))?;
    if !saida.status.success() {
        return Err(format!(
            "powershell falhou: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&saida.stdout).into_owned())
}

/// Por que a VBS não sai pelo registro neste PC; `None` = nenhum sinal de
/// bloqueio. Um bloqueio só do firmware aparece no boot seguinte, pelo estado
/// efetivo.
pub fn vbs_travado<S: Sistema>(s: &S, efetivo: &Efetivo) -> Result<Option<String>, String> {
    let ler = |chave: &str, valor: &str| s.ler_dword(Raiz::Hklm, chave, valor);
    for chave in [DEVICE_GUARD, HVCI] {
        if ler(chave, "Locked")?.is_some_and(|v| v != 0) {
            return Ok(Some(
                "VBS travado por UEFI: o registro não desliga, só o Secure Boot desligado na BIOS (o kit não mexe nisso)"
                    .into(),
            ));
        }
    }
    if ler(DEVICE_GUARD, "Mandatory")?.is_some_and(|v| v != 0) {
        return Ok(Some(
            "VBS obrigatório (Mandatory): o Windows pode não iniciar sem ele".into(),
        ));
    }
    for valor in [
        "EnableVirtualizationBasedSecurity",
        "HypervisorEnforcedCodeIntegrity",
        "LsaCfgFlags",
    ] {
        if ler(POLITICA, valor)?.is_some() {
            return Ok(Some(format!(
                "VBS definido por política de grupo ({valor})"
            )));
        }
    }
    if efetivo.credential_guard {
        return Ok(Some(
            "Credential Guard ligado: depende da VBS e guarda senhas da conta".into(),
        ));
    }
    Ok(None)
}

/// Recursos do Windows ligados que usam o mesmo hipervisor da VBS (Hyper-V,
/// WSL, Sandbox…): continuam funcionando, mas o hipervisor segue carregado.
pub fn recursos_de_hipervisor() -> Result<Vec<String>, String> {
    let nomes = powershell(
        "Get-CimInstance -ClassName Win32_OptionalFeature -Filter 'InstallState=1' | ForEach-Object { $_.Name }",
    )?;
    Ok(de_hipervisor(&nomes))
}

fn de_hipervisor(nomes: &str) -> Vec<String> {
    const RECURSOS: [&str; 6] = [
        "Microsoft-Hyper-V",
        "HypervisorPlatform",
        "VirtualMachinePlatform",
        "Microsoft-Windows-Subsystem-Linux",
        "Containers",
        "Containers-DisposableClientVM",
    ];
    nomes
        .lines()
        .map(str::trim)
        .filter(|n| RECURSOS.iter().any(|r| n.eq_ignore_ascii_case(r)))
        .map(str::to_owned)
        .collect()
}

/// Identidade deste boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdBoot {
    /// Contador de boots do Windows.
    pub id: u32,
    /// Tempo ligado na leitura, em ms.
    pub ligado_ms: u64,
}

impl IdBoot {
    pub fn ler<S: Sistema>(s: &S) -> Result<Self, String> {
        let id = s
            .ler_dword(Raiz::Hklm, PREFETCH, "BootId")?
            .ok_or("contador de boots do Windows (BootId) ausente")?;
        // SAFETY: sem parâmetros nem efeitos; só devolve um contador.
        let ligado_ms = unsafe { GetTickCount64() };
        Ok(Self { id, ligado_ms })
    }

    /// `self` é um boot posterior ao de `antes`?
    pub fn depois_de(&self, antes: &IdBoot) -> bool {
        self.id != antes.id || self.ligado_ms < antes.ligado_ms
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn device_guard_separa_configurado_de_rodando() {
        let ler = |s| device_guard(s).unwrap();
        assert_eq!(
            ler(r#"{"VirtualizationBasedSecurityStatus":2,"SecurityServicesRunning":[1,2]}"#),
            (true, true, true)
        );
        assert_eq!(
            ler(r#"{"VirtualizationBasedSecurityStatus":1,"SecurityServicesRunning":[0]}"#),
            (false, false, false)
        );
        assert!(device_guard("").is_err());
        assert!(device_guard(r#"{"VirtualizationBasedSecurityStatus":2}"#).is_err());
    }

    #[test]
    fn hags_ignora_placa_sem_suporte_e_recusa_divergencia() {
        assert_eq!(hags(&[0b1011, 0]), Ok(Some(true)));
        assert_eq!(hags(&[0b0001]), Ok(Some(false)));
        assert_eq!(hags(&[0, 0]), Ok(None));
        assert!(hags(&[0b0011, 0b0001]).is_err());
    }

    #[test]
    fn boot_novo_pelo_contador_ou_pelo_relogio() {
        let a = IdBoot {
            id: 19,
            ligado_ms: 900_000,
        };
        let b = |id, ligado_ms| IdBoot { id, ligado_ms };
        assert!(!b(19, 950_000).depois_de(&a));
        assert!(b(20, 200_000).depois_de(&a));
        assert!(b(20, 990_000).depois_de(&a));
        assert!(b(19, 200_000).depois_de(&a));
    }

    #[test]
    fn recursos_que_usam_o_hipervisor() {
        let lista = "NetFx3\r\nVirtualMachinePlatform\r\nMicrosoft-Hyper-V\r\nPrinting-Foundation-Features\r\n";
        assert_eq!(
            de_hipervisor(lista),
            ["VirtualMachinePlatform", "Microsoft-Hyper-V"]
        );
    }

    #[test]
    #[ignore = "lê o estado desta máquina"]
    fn le_esta_maquina() {
        println!("{}", Efetivo::ler().unwrap());
    }
}

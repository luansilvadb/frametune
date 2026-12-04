//! Leituras do inventário (fase E0) contra o driver instalado: SOMENTE LEITURA.
//!
//! Ignorados por padrão (máquina de referência: RTX 2060 SUPER, driver 621.40). Rodar com:
//!
//! ```text
//! cargo test -p nvt-drs --test inventario_leitura -- --ignored
//! ```
//!
//! Nenhum teste chama função que altere a sessão ou grave no disco.

use nvt_drs::{EntryOrigin, NvApi, Session, SettingValue};

fn api() -> NvApi {
    match NvApi::load() {
        Ok(a) => a,
        Err(e) => panic!("NvApi::load: {e}"),
    }
}

#[test]
#[ignore = "exige driver NVIDIA (somente leitura)"]
fn enumeracao_de_ids_interna_e_publica() {
    let api = api();
    let (ids, origem) = api.available_setting_ids().expect("available_setting_ids");
    assert_eq!(origem, EntryOrigin::Internal);
    let publica = api
        .available_setting_ids_via(EntryOrigin::Public)
        .expect("pública");
    println!("interna {} pública {}", ids.len(), publica.len());
    // A pública é a lista do SDK (128 no R620); a interna inclui as ocultas.
    assert!(publica.iter().all(|i| ids.contains(i)));
    assert!(ids.len() > publica.len());
    assert!(publica.contains(&0x00A8_79CF));
    assert!(!publica.contains(&0x0005_F543) && ids.contains(&0x0005_F543));
    assert!(!ids.contains(&0x1234_5678));
}

#[test]
#[ignore = "exige driver NVIDIA (somente leitura)"]
fn valores_disponiveis() {
    let api = api();
    let v = api
        .available_setting_values(0x00A8_79CF)
        .expect("vsync")
        .expect("pública responde");
    // VSYNCMODE_DEFAULT = VSYNCMODE_PASSIVE; 7 valores no NvApiDriverSettings.h do R620.
    assert_eq!(v.default, Some(SettingValue::Dword(0x6092_5292)));
    assert_eq!(v.values.len(), 7);
    assert!(v.values.contains(&SettingValue::Dword(0x0841_6747)));
    // Oculta (CPL State) e ID inexistente: -160.
    assert_eq!(api.available_setting_values(0x0005_F543).expect("ok"), None);
    assert_eq!(api.available_setting_values(0x1234_5678).expect("ok"), None);
}

#[test]
#[ignore = "exige driver NVIDIA (somente leitura)"]
fn varredura_dos_perfis() {
    let api = api();
    let s = Session::open(&api).expect("sessão");
    let scan = s.scan_profiles().expect("scan_profiles");
    println!("{} perfis, {} IDs", scan.profiles.len(), scan.by_id.len());
    assert!(scan.profiles.len() > 1000);
    assert!(scan.profiles.iter().filter(|p| p.is_predefined).count() > 1000);
    assert!(scan.by_id.len() > 100);
    // Algum perfil predefinido de jogo traz o CS2.
    assert!(
        scan.profiles
            .iter()
            .any(|p| p.is_predefined && p.apps.iter().any(|a| a.eq_ignore_ascii_case("cs2.exe")))
    );
    let algum = scan
        .by_id
        .keys()
        .find(|&&id| !scan.predefined_values(id, |_| true).is_empty())
        .expect("algum ID com valor predefinido");
    println!(
        "0x{algum:08X}: {:?}",
        scan.predefined_values(*algum, |_| true)
    );
}

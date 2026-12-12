//! Testes unitários (sem driver).

use std::mem::{offset_of, size_of};

use crate::drs::{Setting, SettingLocation, SettingValue};
use crate::error::Error;
use crate::ffi::{self, NvdrsSettingV1, NvdrsValue};
use crate::snapshot::{
    ProfileRef, ProfileSnapshot, RestoreOp, SettingSnapshot, Snapshot, iso8601_utc, restore_plan,
};
use crate::strings::to_unicode_string;

#[test]
fn layouts_e_versoes() {
    assert_eq!(size_of::<NvdrsSettingV1>(), 12320);
    assert_eq!(NvdrsSettingV1::VER, 0x0001_3020);
    assert_eq!(offset_of!(NvdrsSettingV1, setting_name), 4);
    assert_eq!(offset_of!(NvdrsSettingV1, setting_type), 4104);
    assert_eq!(offset_of!(NvdrsSettingV1, setting_location), 4108);
    assert_eq!(offset_of!(NvdrsSettingV1, is_current_predefined), 4112);
    assert_eq!(offset_of!(NvdrsSettingV1, is_predefined_valid), 4116);
    assert_eq!(size_of::<ffi::NvdrsProfileV1>(), 4116);
    assert_eq!(ffi::NvdrsProfileV1::VER, 0x0001_1014);
    assert_eq!(offset_of!(ffi::NvdrsProfileV1, num_of_settings), 4112);
    assert_eq!(size_of::<ffi::NvdrsApplicationV4>(), 20492);
    assert_eq!(ffi::NvdrsApplicationV4::VER, 0x0004_500C);
    assert_eq!(offset_of!(ffi::NvdrsApplicationV4, command_line), 16396);
    assert_eq!(ffi::NvGpuArchInfoV2::VER, 0x0002_0010);
    assert_eq!(NvdrsSettingV1::ZERO.version, NvdrsSettingV1::VER);
}

#[test]
fn utf16_limites() {
    let max = "a".repeat(2047);
    let b = to_unicode_string(&max).expect("2047 cabe");
    assert_eq!(b[2047], 0);
    assert!(matches!(
        to_unicode_string(&"a".repeat(2048)),
        Err(Error::InvalidString { .. })
    ));
    assert!(matches!(
        to_unicode_string("a\0b"),
        Err(Error::InvalidString { .. })
    ));
}

#[test]
fn valores_da_uniao() {
    let mut v = NvdrsValue::ZERO;
    v.set_u64(0x1122_3344_5566_7788);
    assert_eq!(v.u64(), 0x1122_3344_5566_7788);
    v.set_binary(&[1, 2, 3, 4, 5]);
    assert_eq!(v.raw[0], 5);
    assert_eq!(v.binary(), vec![1, 2, 3, 4, 5]);
    v.set_wide(&to_unicode_string("ção").expect("cabe"));
    assert_eq!(v.wstr(), "ção");
    v.set_u32(1.5f32.to_bits());
    assert_eq!(v.f32(), 1.5);
}

#[test]
fn setting_user_specified() {
    let mut raw = NvdrsSettingV1::ZERO;
    raw.setting_id = 0x10E4_1DF3;
    raw.setting_type = ffi::NVDRS_DWORD_TYPE;
    raw.current_value.set_u32(5);
    raw.is_predefined_valid = 1;
    raw.predefined_value.set_u32(0);
    let s = Setting::from_raw(&raw).expect("tipo conhecido");
    assert_eq!(s.value, SettingValue::Dword(5));
    assert_eq!(s.predefined, Some(SettingValue::Dword(0)));
    assert_eq!(s.location, SettingLocation::Current);
    assert!(s.is_user_specified());

    raw.is_current_predefined = 1;
    assert!(!Setting::from_raw(&raw).expect("ok").is_user_specified());
    raw.is_current_predefined = 0;
    raw.setting_location = 2;
    assert!(!Setting::from_raw(&raw).expect("ok").is_user_specified());
    raw.setting_type = 99;
    assert!(Setting::from_raw(&raw).is_none());
}

fn snap(profiles: Vec<ProfileSnapshot>) -> Snapshot {
    Snapshot {
        format: crate::SNAPSHOT_FORMAT,
        driver_version: 62140,
        driver_branch: "r621_20".into(),
        captured_at: iso8601_utc(0),
        captured_at_unix: 0,
        profiles,
        missing_applications: vec![],
    }
}

fn st(id: u32, v: u32, predefined_valid: bool) -> SettingSnapshot {
    SettingSnapshot {
        id,
        name: String::new(),
        value: SettingValue::Dword(v),
        predefined_valid,
    }
}

fn perfil(r: ProfileRef, apps: &[&str], settings: Vec<SettingSnapshot>) -> ProfileSnapshot {
    ProfileSnapshot {
        name: match &r {
            ProfileRef::Base => "Base Profile".into(),
            ProfileRef::Named(n) => n.clone(),
        },
        profile: r,
        is_predefined: false,
        applications: apps.iter().map(|s| s.to_string()).collect(),
        settings,
    }
}

#[test]
fn plano_de_restauracao() {
    let wd = ProfileRef::Named("WARDOGS".into());
    let alvo = snap(vec![
        perfil(
            ProfileRef::Base,
            &[],
            vec![st(10, 1, false), st(11, 2, false)],
        ),
        perfil(wd.clone(), &["w.exe"], vec![st(20, 5, true)]),
        perfil(
            ProfileRef::Named("Novo".into()),
            &["n.exe"],
            vec![st(30, 7, false)],
        ),
    ]);
    let atual = snap(vec![
        perfil(
            ProfileRef::Base,
            &[],
            vec![st(10, 1, false), st(11, 3, false), st(12, 4, true)],
        ),
        perfil(wd.clone(), &["W.EXE"], vec![st(21, 1, false)]),
    ]);
    let plano = restore_plan(&alvo, &atual);
    assert_eq!(
        plano.ops,
        vec![
            RestoreOp::Set {
                profile: ProfileRef::Base,
                id: 11,
                value: SettingValue::Dword(2)
            },
            RestoreOp::Reset {
                profile: ProfileRef::Base,
                id: 12,
                predefined_valid: true
            },
            RestoreOp::Set {
                profile: wd.clone(),
                id: 20,
                value: SettingValue::Dword(5)
            },
            RestoreOp::Reset {
                profile: wd,
                id: 21,
                predefined_valid: false
            },
            RestoreOp::CreateProfile {
                name: "Novo".into()
            },
            RestoreOp::CreateApplication {
                profile: ProfileRef::Named("Novo".into()),
                exe: "n.exe".into()
            },
            RestoreOp::Set {
                profile: ProfileRef::Named("Novo".into()),
                id: 30,
                value: SettingValue::Dword(7)
            },
        ]
    );
    assert!(restore_plan(&alvo, &alvo).is_empty());
}

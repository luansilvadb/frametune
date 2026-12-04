//! Leituras do inventário de settings (fase E0): os IDs que o driver reconhece, o padrão e os
//! valores válidos de cada um, e a varredura de todos os perfis com os valores predefinidos
//! pela NVIDIA.
//!
//! **Só leitura.** Nada aqui altera a sessão nem grava no disco: as funções usam apenas
//! `EnumAvailableSettingIds`, `EnumAvailableSettingValues`, `EnumProfiles`, `GetProfileInfo`,
//! `EnumApplications` e `EnumSettings`.

use std::collections::BTreeMap;

use crate::api::{EntryOrigin, NvApi};
use crate::drs::{Session, SettingLocation, SettingValue};
use crate::error::Result;
use crate::ffi::{self, id};

/// Capacidade inicial do vetor de IDs; dobra a cada `NVAPI_END_ENUMERATION` até o teto.
const IDS_INICIAL: usize = 4096;
const IDS_TETO: usize = 1 << 20;

/// Resultado de `NvAPI_DRS_EnumAvailableSettingValues` para um ID.
#[derive(Debug, Clone, PartialEq)]
pub struct AvailableValues {
    pub setting_id: u32,
    /// `NVDRS_SETTING_TYPE` bruto.
    pub setting_type: u32,
    /// Padrão do driver (`None` se o tipo for desconhecido).
    pub default: Option<SettingValue>,
    /// Valores válidos que o driver enumera (até 100; vazio para faixas livres e textos).
    pub values: Vec<SettingValue>,
}

impl NvApi {
    /// IDs de todas as settings que o driver reconhece (`NvAPI_DRS_EnumAvailableSettingIds`),
    /// pela entrada interna (sem o filtro de ocultas) com fallback para a pública. Devolve
    /// também qual das duas respondeu.
    pub fn available_setting_ids(&self) -> Result<(Vec<u32>, EntryOrigin)> {
        let origem = if self
            .ptr(id::interno::DRS_ENUM_AVAILABLE_SETTING_IDS)
            .is_some()
        {
            EntryOrigin::Internal
        } else {
            EntryOrigin::Public
        };
        self.available_setting_ids_via(origem).map(|v| (v, origem))
    }

    /// Como [`NvApi::available_setting_ids`], só pela entrada pedida (sem fallback), para
    /// comparar a interna com a pública. Entrada ausente vira [`Error::FunctionUnavailable`].
    pub fn available_setting_ids_via(&self, origem: EntryOrigin) -> Result<Vec<u32>> {
        const F: &str = "NvAPI_DRS_EnumAvailableSettingIds";
        let idf = match origem {
            EntryOrigin::Internal => id::interno::DRS_ENUM_AVAILABLE_SETTING_IDS,
            EntryOrigin::Public => id::DRS_ENUM_AVAILABLE_SETTING_IDS,
        };
        let f: ffi::FnEnumAvailableSettingIds = self.resolve(idf, F)?;
        let mut cap = IDS_INICIAL;
        loop {
            let mut ids = vec![0u32; cap];
            let mut n = cap as u32;
            // SAFETY: vetor com `n` posições; `n` entra com a capacidade e sai com a contagem.
            let st = unsafe { f(ids.as_mut_ptr(), &mut n) };
            if st == ffi::NVAPI_END_ENUMERATION && cap < IDS_TETO {
                cap *= 2;
                continue;
            }
            self.check(F, st)?;
            ids.truncate((n as usize).min(cap));
            return Ok(ids);
        }
    }

    /// Padrão e valores válidos de `setting_id` (`NvAPI_DRS_EnumAvailableSettingValues`, só
    /// entrada pública: o NPI 3.0.2.3 também usa só ela). `Ok(None)` = o driver respondeu
    /// -160 (`NVAPI_SETTING_NOT_FOUND`).
    pub fn available_setting_values(&self, setting_id: u32) -> Result<Option<AvailableValues>> {
        const F: &str = "NvAPI_DRS_EnumAvailableSettingValues";
        let f: ffi::FnEnumAvailableSettingValues =
            self.resolve(id::DRS_ENUM_AVAILABLE_SETTING_VALUES, F)?;
        let mut v = ffi::NvdrsSettingValues::boxed();
        let mut n = ffi::NVAPI_SETTING_MAX_VALUES as u32;
        // SAFETY: estrutura de 414 112 bytes no heap com a versão preenchida; `n` = capacidade
        // do vetor `settingValues` (100).
        let st = unsafe { f(setting_id, &mut n, &mut *v) };
        if st == ffi::NVAPI_SETTING_NOT_FOUND {
            return Ok(None);
        }
        self.check(F, st)?;
        let n = (n as usize)
            .min(v.num_setting_values as usize)
            .min(ffi::NVAPI_SETTING_MAX_VALUES);
        let values = v.setting_values[..n]
            .iter()
            .filter_map(|x| SettingValue::from_raw(v.setting_type, x))
            .collect();
        Ok(Some(AvailableValues {
            setting_id,
            setting_type: v.setting_type,
            default: SettingValue::from_raw(v.setting_type, &v.default_value),
            values,
        }))
    }
}

/// Perfil visto na varredura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedProfile {
    pub name: String,
    pub is_predefined: bool,
    /// Executáveis do perfil (`appName`), como o driver os guarda.
    pub apps: Vec<String>,
}

/// Uma setting gravada num perfil.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingUse {
    /// Índice em [`ProfileScan::profiles`].
    pub profile: usize,
    /// Valor predefinido pela NVIDIA (`isPredefinedValid`), se houver.
    pub predefined: Option<SettingValue>,
    /// Valor atual (pode ter sido gravado pelo usuário).
    pub current: SettingValue,
    pub location: SettingLocation,
}

/// Varredura de todos os perfis da sessão: por ID, os perfis que o gravam.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileScan {
    pub profiles: Vec<ScannedProfile>,
    pub by_id: BTreeMap<u32, Vec<SettingUse>>,
    /// Nome que `EnumSettings` devolveu para o ID, quando não vazio.
    pub names: BTreeMap<u32, String>,
}

impl ProfileScan {
    /// Valores **predefinidos pela NVIDIA** de `setting_id` nos perfis predefinidos que
    /// passam em `filtro`, com os índices dos perfis, do valor mais usado ao menos usado.
    /// Valores só do usuário (sem `isPredefinedValid`) não entram.
    pub fn predefined_values(
        &self,
        setting_id: u32,
        filtro: impl Fn(&ScannedProfile) -> bool,
    ) -> Vec<(SettingValue, Vec<usize>)> {
        let mut grupos: Vec<(SettingValue, Vec<usize>)> = Vec::new();
        for u in self.by_id.get(&setting_id).into_iter().flatten() {
            let perfil = &self.profiles[u.profile];
            let Some(v) = &u.predefined else { continue };
            if !perfil.is_predefined || !filtro(perfil) {
                continue;
            }
            match grupos.iter_mut().find(|(x, _)| x == v) {
                Some((_, ps)) => ps.push(u.profile),
                None => grupos.push((v.clone(), vec![u.profile])),
            }
        }
        grupos.sort_by_key(|g| std::cmp::Reverse(g.1.len()));
        grupos
    }
}

impl Session<'_> {
    /// Varre todos os perfis (`EnumProfiles` + `GetProfileInfo` + `EnumApplications` +
    /// `EnumSettings`, pela entrada interna, que inclui as ocultas). Só leitura.
    pub fn scan_profiles(&self) -> Result<ProfileScan> {
        let mut scan = ProfileScan::default();
        for p in self.enum_profiles()? {
            let indice = scan.profiles.len();
            let info = self.profile_info(p)?;
            let apps = if info.num_apps > 0 {
                self.enum_applications(p)?
                    .into_iter()
                    .map(|a| a.app_name)
                    .collect()
            } else {
                Vec::new()
            };
            scan.profiles.push(ScannedProfile {
                name: info.name,
                is_predefined: info.is_predefined,
                apps,
            });
            if info.num_settings == 0 {
                continue;
            }
            for s in self.enum_settings(p)? {
                if !s.name.is_empty() {
                    scan.names.entry(s.id).or_insert_with(|| s.name.clone());
                }
                scan.by_id.entry(s.id).or_default().push(SettingUse {
                    profile: indice,
                    predefined: s.predefined,
                    current: s.value,
                    location: s.location,
                });
            }
        }
        Ok(scan)
    }
}

//! Snapshot de antes (`snapshot-antes.json`) e a comparação depois do
//! Desfazer: perfil base, perfis dos exes dos simuladores, o perfil de teste
//! (pelo nome) e os valores do registro que a base tocou.

use std::collections::BTreeMap;

use nv_tuner::motor::sistema::{Anterior, Local, Sistema};
use nvt_drs::{ProfileRef, Session, SettingSnapshot, SettingValue, Snapshot};
use serde::{Deserialize, Serialize};

use crate::jogo_teste::{EXES_DE_TESTE, PERFIL_TESTE};

/// Exes cujos perfis entram no snapshot: os dos dois simuladores, nos dois
/// cenários.
pub(crate) const EXES_DOS_SIMULADORES: [&str; 4] = [
    "nvt-sim.exe",
    EXES_DE_TESTE[0],
    "nvt-bevy.exe",
    EXES_DE_TESTE[1],
];

/// Perfil de teste, pelo nome (pode existir sem nenhum exe de teste).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PerfilTeste {
    pub apps: Vec<String>,
    pub settings: Vec<SettingSnapshot>,
}

/// Valor de um lugar do registro antes de a base gravar ali.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ValorRegistro {
    pub local: Local,
    pub anterior: Anterior,
}

/// O que havia antes do preparo e de qualquer gravação.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Retrato {
    pub drs: Snapshot,
    pub perfil_teste: Option<PerfilTeste>,
    /// Lugares do registro que a base tocou, com o valor de antes (anotados
    /// antes de cada gravação nova).
    #[serde(default)]
    pub registro: Vec<ValorRegistro>,
}

fn texto(e: nvt_drs::Error) -> String {
    e.to_string()
}

/// Captura o DRS (só lê). O registro começa vazio.
pub(crate) fn capturar(s: &Session<'_>) -> Result<Retrato, String> {
    let drs = nvt_drs::capture(s, &EXES_DOS_SIMULADORES).map_err(texto)?;
    let perfil_teste = match s.find_profile_by_name(PERFIL_TESTE).map_err(texto)? {
        None => None,
        Some(p) => {
            let mut apps: Vec<String> = s
                .enum_applications(p)
                .map_err(texto)?
                .into_iter()
                .map(|a| a.app_name)
                .collect();
            apps.sort_by_key(|a| a.to_lowercase());
            let settings = s
                .enum_settings(p)
                .map_err(texto)?
                .into_iter()
                .filter(|x| x.is_user_specified())
                .map(|x| SettingSnapshot {
                    id: x.id,
                    name: x.name,
                    predefined_valid: x.predefined.is_some(),
                    value: x.value,
                })
                .collect();
            Some(PerfilTeste { apps, settings })
        }
    };
    Ok(Retrato {
        drs,
        perfil_teste,
        registro: Vec::new(),
    })
}

/// Valor atual de um lugar do registro, no formato do original.
pub(crate) fn ler_anterior<S: Sistema>(s: &S, l: &Local) -> Result<Anterior, String> {
    Ok(match &l.item {
        None => Anterior::Dword(s.ler_dword(l.raiz, &l.chave, &l.valor)?),
        Some(_) => Anterior::Texto(s.ler_texto(l.raiz, &l.chave, &l.valor)?),
    })
}

/// Lugares do registro que não estão como antes.
pub(crate) fn diferencas_registro<S: Sistema>(s: &S, antes: &[ValorRegistro]) -> Vec<String> {
    antes
        .iter()
        .filter_map(|v| match ler_anterior(s, &v.local) {
            Ok(agora) if agora == v.anterior => None,
            Ok(agora) => Some(format!(
                "{}: {:?} antes, {:?} agora",
                v.local.descricao(),
                v.anterior,
                agora
            )),
            Err(e) => Some(format!("{}: {e}", v.local.descricao())),
        })
        .collect()
}

fn nome_perfil(r: &ProfileRef) -> String {
    match r {
        ProfileRef::Base => "global".into(),
        ProfileRef::Named(n) => format!("“{n}”"),
    }
}

fn chave(r: &ProfileRef) -> Option<String> {
    match r {
        ProfileRef::Base => None,
        ProfileRef::Named(n) => Some(n.to_lowercase()),
    }
}

fn conjunto(v: &[String]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().map(|a| a.to_lowercase()).collect();
    v.sort();
    v.dedup();
    v
}

fn mostrar(v: Option<&SettingValue>) -> String {
    match v {
        None => "não gravada".into(),
        Some(SettingValue::Dword(x)) => format!("{x} (0x{x:X})"),
        Some(outro) => format!("{outro:?}"),
    }
}

fn diferencas_settings(
    perfil: &str,
    antes: &[SettingSnapshot],
    depois: &[SettingSnapshot],
    v: &mut Vec<String>,
) {
    let mapa = |s: &[SettingSnapshot]| -> BTreeMap<u32, SettingValue> {
        s.iter().map(|x| (x.id, x.value.clone())).collect()
    };
    let (a, d) = (mapa(antes), mapa(depois));
    let mut ids: Vec<u32> = a.keys().chain(d.keys()).copied().collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        if a.get(&id) != d.get(&id) {
            v.push(format!(
                "0x{id:08X} em {perfil}: {} antes, {} agora",
                mostrar(a.get(&id)),
                mostrar(d.get(&id))
            ));
        }
    }
}

/// Diferenças de DRS entre o snapshot de antes e o de agora (a hora da
/// captura não conta). Vazio = igual.
pub(crate) fn diferencas(antes: &Retrato, depois: &Retrato) -> Vec<String> {
    let mut v = Vec::new();
    let (a, d) = (&antes.drs, &depois.drs);
    if a.driver_version != d.driver_version {
        v.push(format!(
            "driver mudou: {} antes, {} agora",
            a.driver_version, d.driver_version
        ));
    }
    for pa in &a.profiles {
        let nome = nome_perfil(&pa.profile);
        match d
            .profiles
            .iter()
            .find(|x| chave(&x.profile) == chave(&pa.profile))
        {
            None => v.push(format!("o perfil {nome} sumiu")),
            Some(pd) => {
                if conjunto(&pa.applications) != conjunto(&pd.applications) {
                    v.push(format!(
                        "exes do perfil {nome}: {:?} antes, {:?} agora",
                        pa.applications, pd.applications
                    ));
                }
                diferencas_settings(&nome, &pa.settings, &pd.settings, &mut v);
            }
        }
    }
    for pd in &d.profiles {
        if !a
            .profiles
            .iter()
            .any(|x| chave(&x.profile) == chave(&pd.profile))
        {
            v.push(format!(
                "perfil {} novo com {:?}",
                nome_perfil(&pd.profile),
                pd.applications
            ));
        }
    }
    if conjunto(&a.missing_applications) != conjunto(&d.missing_applications) {
        v.push(format!(
            "exes sem perfil: {:?} antes, {:?} agora",
            a.missing_applications, d.missing_applications
        ));
    }
    let teste = format!("“{PERFIL_TESTE}”");
    match (&antes.perfil_teste, &depois.perfil_teste) {
        (None, None) => {}
        (Some(_), None) => v.push(format!("o perfil {teste} sumiu")),
        (None, Some(p)) => v.push(format!("o perfil {teste} ficou (exes {:?})", p.apps)),
        (Some(pa), Some(pd)) => {
            if conjunto(&pa.apps) != conjunto(&pd.apps) {
                v.push(format!(
                    "exes do perfil {teste}: {:?} antes, {:?} agora",
                    pa.apps, pd.apps
                ));
            }
            diferencas_settings(&teste, &pa.settings, &pd.settings, &mut v);
        }
    }
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod testes {
    use nvt_drs::ProfileSnapshot;

    use super::*;

    fn setting(id: u32, valor: u32) -> SettingSnapshot {
        SettingSnapshot {
            id,
            name: String::new(),
            value: SettingValue::Dword(valor),
            predefined_valid: false,
        }
    }

    fn retrato(hora: u64, base: Vec<SettingSnapshot>, teste: Option<PerfilTeste>) -> Retrato {
        Retrato {
            drs: Snapshot {
                format: nvt_drs::SNAPSHOT_FORMAT,
                driver_version: 62140,
                driver_branch: "r620".into(),
                captured_at: format!("{hora}"),
                captured_at_unix: hora,
                profiles: vec![ProfileSnapshot {
                    profile: ProfileRef::Base,
                    name: "Base Profile".into(),
                    is_predefined: true,
                    applications: vec![],
                    settings: base,
                }],
                missing_applications: EXES_DOS_SIMULADORES.map(String::from).to_vec(),
            },
            perfil_teste: teste,
            registro: vec![],
        }
    }

    #[test]
    fn igual_salvo_a_hora() {
        let a = retrato(1, vec![setting(1, 2)], None);
        let b = retrato(2, vec![setting(1, 2)], None);
        assert!(diferencas(&a, &b).is_empty());
        // Ida e volta pelo JSON do arquivo.
        let json = serde_json::to_string(&a).unwrap();
        let volta: Retrato = serde_json::from_str(&json).unwrap();
        assert!(diferencas(&a, &volta).is_empty());
    }

    #[test]
    fn acha_cada_diferenca() {
        let a = retrato(1, vec![setting(1, 2), setting(3, 4)], None);
        // Setting mudou, setting nova, setting que sumiu.
        let b = retrato(1, vec![setting(1, 5), setting(9, 9)], None);
        let d = diferencas(&a, &b);
        assert_eq!(d.len(), 3, "{d:?}");
        assert!(
            d.iter()
                .any(|x| x.contains("0x00000001") && x.contains("global"))
        );

        // Perfil de teste que o kit criou e ficou.
        let teste = PerfilTeste {
            apps: vec!["nvt-bevy-jogo.exe".into()],
            settings: vec![setting(0x1057_EB71, 1)],
        };
        let c = retrato(1, vec![setting(1, 2), setting(3, 4)], Some(teste.clone()));
        let d = diferencas(&a, &c);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].contains("ficou"));

        // Perfil de teste que já existia: settings e apps comparados.
        let mut outro = teste.clone();
        outro.settings.clear();
        outro.apps.push("x.exe".into());
        let d = diferencas(
            &c,
            &retrato(1, vec![setting(1, 2), setting(3, 4)], Some(outro)),
        );
        assert_eq!(d.len(), 2, "{d:?}");

        // Exe que passou a ter perfil.
        let mut e = a.clone();
        e.drs.missing_applications.pop();
        assert_eq!(diferencas(&a, &e).len(), 1);
    }
}

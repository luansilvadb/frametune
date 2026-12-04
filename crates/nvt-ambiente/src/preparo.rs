//! Preparo do jogo de teste no DRS: o exe de teste entra no perfil de teste
//! (criado se não existir). Antes de gravar, o registro diz o que o kit criou
//! (`perfil_criado`, `apps_adicionados`) e o que já havia (`apps_antes`); o
//! Desfazer apaga só isso. **Não grava setting**: quem grava é a base (a regra
//! por jogo de energia, se estiver nas regras aplicadas).

use std::path::PathBuf;

use nvt_drs::{NvApi, Session};
use serde::{Deserialize, Serialize};

use crate::jogo_teste::{EXES_DE_TESTE, JogoTeste, PERFIL_TESTE};

/// O que o preparo fez (vai para `ambiente.json` antes de qualquer gravação).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preparo {
    /// Exe de teste.
    pub exe: String,
    /// Cópia do simulador com o nome do exe de teste.
    pub copia: PathBuf,
    /// O kit criou o perfil de teste (e o apaga no fim).
    pub perfil_criado: bool,
    /// Apps do perfil de teste antes do kit (perfil que já existia).
    #[serde(default)]
    pub apps_antes: Vec<String>,
    /// Apps que o kit pôs no perfil de teste.
    #[serde(default)]
    pub apps_adicionados: Vec<String>,
}

impl Preparo {
    /// Apagar o perfil de teste no Desfazer: só se o kit o criou.
    pub fn apagar_perfil(&self) -> bool {
        self.perfil_criado
    }

    /// Apps a tirar do perfil de teste: só os que o kit adicionou (e que não
    /// estavam lá antes).
    pub fn apps_a_apagar(&self) -> Vec<&str> {
        self.apps_adicionados
            .iter()
            .filter(|a| !self.apps_antes.iter().any(|b| b.eq_ignore_ascii_case(a)))
            .map(String::as_str)
            .collect()
    }
}

fn texto(e: nvt_drs::Error) -> String {
    e.to_string()
}

/// Lê o DRS e decide o preparo (só lê). Recusa se o exe de teste estiver em
/// outro perfil.
pub(crate) fn planejar(s: &Session<'_>, jogo: &JogoTeste) -> Result<Preparo, String> {
    if let Some((p, _)) = s.find_application(&jogo.exe).map_err(texto)? {
        let nome = s.profile_info(p).map_err(texto)?.name;
        if !nome.eq_ignore_ascii_case(PERFIL_TESTE) {
            return Err(format!(
                "{} já está no perfil “{nome}” do driver: tire-o antes",
                jogo.exe
            ));
        }
    }
    let perfil = s.find_profile_by_name(PERFIL_TESTE).map_err(texto)?;
    let apps_antes: Vec<String> = match perfil {
        Some(p) => s
            .enum_applications(p)
            .map_err(texto)?
            .into_iter()
            .map(|a| a.app_name)
            .collect(),
        None => Vec::new(),
    };
    let ja_tem = apps_antes.iter().any(|a| a.eq_ignore_ascii_case(&jogo.exe));
    Ok(Preparo {
        exe: jogo.exe.clone(),
        copia: jogo.origem.with_file_name(&jogo.exe),
        perfil_criado: perfil.is_none(),
        apps_antes,
        apps_adicionados: if ja_tem {
            Vec::new()
        } else {
            vec![jogo.exe.clone()]
        },
    })
}

/// Cria o perfil (se o preparo diz que o kit cria) e associa os apps; grava
/// se mudou algo. De novo sobre um preparo já feito, não faz nada.
pub(crate) fn executar(s: &Session<'_>, p: &Preparo) -> Result<(), String> {
    let mut mudou = false;
    let perfil = match s.find_profile_by_name(PERFIL_TESTE).map_err(texto)? {
        Some(perfil) => perfil,
        None if p.perfil_criado => {
            mudou = true;
            s.create_profile(PERFIL_TESTE).map_err(texto)?
        }
        None => return Err(format!("o perfil “{PERFIL_TESTE}” sumiu durante o preparo")),
    };
    for app in &p.apps_adicionados {
        if s.find_application(app).map_err(texto)?.is_none() {
            s.create_application(perfil, app, None).map_err(texto)?;
            mudou = true;
        }
    }
    if mudou {
        s.save().map_err(texto)
    } else {
        Ok(())
    }
}

/// O exe de teste está no perfil de teste?
pub(crate) fn exe_no_perfil(s: &Session<'_>, exe: &str) -> Result<bool, String> {
    Ok(match s.find_application(exe).map_err(texto)? {
        Some((p, _)) => s
            .profile_info(p)
            .map_err(texto)?
            .name
            .eq_ignore_ascii_case(PERFIL_TESTE),
        None => false,
    })
}

/// Desfaz no DRS: apaga o perfil de teste se o kit o criou; senão, tira só os
/// apps que o kit adicionou. Grava. Devolve quantas operações fez.
pub(crate) fn desfazer_no_drs(s: &Session<'_>, p: &Preparo) -> Result<usize, String> {
    let Some(perfil) = s.find_profile_by_name(PERFIL_TESTE).map_err(texto)? else {
        return Ok(0);
    };
    let mut n = 0;
    if p.apagar_perfil() {
        s.delete_profile(perfil).map_err(texto)?;
        n += 1;
    } else {
        let apps: Vec<String> = s
            .enum_applications(perfil)
            .map_err(texto)?
            .into_iter()
            .map(|a| a.app_name)
            .collect();
        for app in p.apps_a_apagar() {
            if apps.iter().any(|a| a.eq_ignore_ascii_case(app)) {
                s.delete_application(perfil, app).map_err(texto)?;
                n += 1;
            }
        }
    }
    if n > 0 {
        s.save().map_err(texto)?;
    }
    Ok(n)
}

/// Confere, relendo, que o preparo foi desfeito. Devolve o que sobrou.
pub(crate) fn sobras(s: &Session<'_>, p: &Preparo) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    if p.apagar_perfil()
        && s.find_profile_by_name(PERFIL_TESTE)
            .map_err(texto)?
            .is_some()
    {
        v.push(format!(
            "o perfil “{PERFIL_TESTE}” criado pelo kit ainda existe"
        ));
    }
    for app in p.apps_a_apagar() {
        if exe_no_perfil(s, app)? {
            v.push(format!("{app} ainda está no perfil “{PERFIL_TESTE}”"));
        }
    }
    if p.copia.exists() {
        v.push(format!("a cópia {} não foi apagada", p.copia.display()));
    }
    Ok(v)
}

/// Exes de teste presentes no DRS: `(exe, perfil)` (`find_application`).
pub fn exes_de_teste_no_drs() -> Result<Vec<(String, String)>, String> {
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    let mut v = Vec::new();
    for exe in EXES_DE_TESTE {
        if let Some((p, _)) = s.find_application(exe).map_err(texto)? {
            v.push((exe.to_owned(), s.profile_info(p).map_err(texto)?.name));
        }
    }
    Ok(v)
}

/// Apps do perfil de teste; `None` se o perfil não existe.
pub fn apps_do_perfil_de_teste() -> Result<Option<Vec<String>>, String> {
    let api = NvApi::load().map_err(texto)?;
    let s = Session::open(&api).map_err(texto)?;
    let Some(p) = s.find_profile_by_name(PERFIL_TESTE).map_err(texto)? else {
        return Ok(None);
    };
    Ok(Some(
        s.enum_applications(p)
            .map_err(texto)?
            .into_iter()
            .map(|a| a.app_name)
            .collect(),
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_apaga_o_que_criou() {
        // Perfil criado pelo kit: apaga o perfil (com o app que o kit pôs).
        let criado = Preparo {
            exe: "nvt-bevy-jogo.exe".into(),
            copia: PathBuf::from(r"target\nvt-bevy\release\nvt-bevy-jogo.exe"),
            perfil_criado: true,
            apps_antes: vec![],
            apps_adicionados: vec!["nvt-bevy-jogo.exe".into()],
        };
        let json = serde_json::to_string(&criado).unwrap();
        for campo in ["perfil_criado", "apps_antes", "apps_adicionados"] {
            assert!(json.contains(campo), "{json}");
        }
        let volta: Preparo = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, criado);
        assert!(volta.apagar_perfil());
        assert_eq!(volta.apps_a_apagar(), ["nvt-bevy-jogo.exe"]);

        // Perfil que já existia com outro app: só o app adicionado sai.
        let existia = Preparo {
            perfil_criado: false,
            apps_antes: vec!["nvt-sim-jogo.exe".into()],
            ..criado.clone()
        };
        let volta: Preparo =
            serde_json::from_str(&serde_json::to_string(&existia).unwrap()).unwrap();
        assert!(!volta.apagar_perfil());
        assert_eq!(volta.apps_a_apagar(), ["nvt-bevy-jogo.exe"]);

        // O exe já estava no perfil: nada a apagar.
        let ja_estava = Preparo {
            perfil_criado: false,
            apps_antes: vec!["NVT-BEVY-JOGO.EXE".into()],
            apps_adicionados: vec!["nvt-bevy-jogo.exe".into()],
            ..criado
        };
        assert!(!ja_estava.apagar_perfil());
        assert!(ja_estava.apps_a_apagar().is_empty());

        // Registro antigo sem as listas ainda carrega.
        let minimo: Preparo =
            serde_json::from_str(r#"{"exe":"a.exe","copia":"a.exe","perfil_criado":false}"#)
                .unwrap();
        assert!(minimo.apps_a_apagar().is_empty());
    }
}

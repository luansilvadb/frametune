//! Correções do driver ([`CorrecaoDriver`]): acha, no perfil global e nos
//! perfis dos jogos, o valor que alguém gravou e que faz mal, e o tira (ou
//! troca). O original vai para o Estado como o de qualquer ajuste, e o
//! Desfazer o grava de volta.

use nvt_drs::{ProfileRef, SettingValue};

use super::driver::DriverStore;
use super::estado::Original;
use super::{nome_perfil, proprio, txt};
use crate::nucleo::{Alvo, Catalogo, ConjuntoRegras, CorrecaoDriver, PerfilAlvo};

/// Um valor gravado a corrigir num perfil.
#[derive(Debug, Clone, PartialEq)]
pub struct CorrecaoPendente {
    pub alvo: Alvo,
    pub perfil: ProfileRef,
    /// Nome no catálogo.
    pub setting: String,
    pub id: u32,
    /// O valor gravado hoje.
    pub atual: SettingValue,
    /// `None` = remover (volta ao predefinido da NVIDIA ou ao padrão do driver).
    pub para: Option<u32>,
    /// Id da correção que pediu.
    pub regra: String,
}

fn tipo_do_perfil(perfil: &ProfileRef) -> PerfilAlvo {
    match perfil {
        ProfileRef::Base => PerfilAlvo::Global,
        ProfileRef::Named(_) => PerfilAlvo::Jogos,
    }
}

/// O que corrigir num perfil que existe. Só lê.
pub(super) fn no_perfil<S: DriverStore>(
    driver: &S,
    regras: &ConjuntoRegras,
    perfil: &ProfileRef,
    alvo: &Alvo,
) -> Result<Vec<CorrecaoPendente>, String> {
    let gravado = |id| -> Result<_, String> {
        let lido = driver.ler_setting(perfil, id).map_err(txt)?;
        Ok(proprio(lido.as_ref()).cloned())
    };
    let mut v: Vec<CorrecaoPendente> = Vec::new();
    let tipo = tipo_do_perfil(perfil);
    for c in regras.correcoes.iter().filter(|c| c.alcanca(tipo)) {
        if !faz_mal(c, gravado(c.setting.id)?.as_ref()) {
            continue;
        }
        let alvos =
            std::iter::once((&c.setting, c.gravar)).chain(c.junto.iter().map(|s| (s, None::<u32>)));
        for (setting, para) in alvos {
            if v.iter().any(|x| x.id == setting.id) {
                continue;
            }
            if let Some(s) = gravado(setting.id)? {
                v.push(CorrecaoPendente {
                    alvo: alvo.clone(),
                    perfil: perfil.clone(),
                    setting: setting.nome.clone(),
                    id: setting.id,
                    atual: s.value,
                    para,
                    regra: c.id.clone(),
                });
            }
        }
    }
    Ok(v)
}

/// O valor gravado (se há um) faz mal para esta correção?
fn faz_mal(c: &CorrecaoDriver, gravado: Option<&nvt_drs::Setting>) -> bool {
    gravado.is_some_and(|s| {
        let fabrica = s.predefined.as_ref().and_then(SettingValue::as_u32);
        s.value.as_u32().is_some_and(|v| c.faz_mal(v, fabrica))
    })
}

/// O original é de um lugar que uma correção cuida: fora do plano, ele não
/// volta sozinho (voltaria o valor ruim), só pelo Desfazer. Se a correção sair
/// das regras, o original volta como qualquer ajuste que saiu do plano.
pub(super) fn cuida(regras: &ConjuntoRegras, o: &Original) -> bool {
    let tipo = tipo_do_perfil(&o.perfil);
    regras
        .correcoes
        .iter()
        .any(|c| c.alcanca(tipo) && c.ids().any(|id| id == o.id))
}

/// Faz a correção na sessão (sem salvar). `false` = já não há valor gravado.
pub(super) fn corrigir<S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    c: &CorrecaoPendente,
) -> Result<bool, String> {
    let erro = |e: String| format!("{} em {}: {e}", c.setting, nome_perfil(&c.perfil));
    if !catalogo
        .por_id(c.id)
        .is_some_and(|d| c.para.is_none_or(|v| d.aceita(v)))
    {
        return Err(erro("fora da lista permitida".into()));
    }
    let lido = driver
        .ler_setting(&c.perfil, c.id)
        .map_err(|e| erro(txt(e)))?;
    let Some(s) = proprio(lido.as_ref()) else {
        return Ok(false);
    };
    match c.para {
        None => driver.remover_setting(&c.perfil, c.id, s.predefined.is_some()),
        Some(v) => driver.gravar_setting(&c.perfil, c.id, &SettingValue::Dword(v)),
    }
    .map_err(|e| erro(txt(e)))?;
    Ok(true)
}

/// A releitura mostra a correção?
pub(super) fn confere<S: DriverStore>(driver: &S, c: &CorrecaoPendente) -> bool {
    driver
        .ler_setting(&c.perfil, c.id)
        .is_ok_and(|lido| match c.para {
            None => proprio(lido.as_ref()).is_none(),
            Some(v) => lido.and_then(|s| s.value.as_u32()) == Some(v),
        })
}

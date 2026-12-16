//! Correções do driver (`[[correcao]]` nos arquivos de regras): o app só age num
//! valor que **alguém gravou** no perfil e que faz mal, no perfil global e nos
//! perfis dos jogos instalados. A correção volta ao valor de fábrica da NVIDIA
//! (remove o gravado) ou grava um valor do catálogo. Valor de fábrica, neutro
//! ou ausente fica como está.
//!
//! Uma correção nunca disputa uma setting com uma regra que grava
//! ([`Rule`]) no mesmo tipo de perfil: a carga recusa.

use std::collections::BTreeSet;
use std::iter;

use serde::{Deserialize, Serialize};

use crate::nucleo::catalogo::Catalogo;
use crate::nucleo::rules::{ErroRegra, Escopo, Rule, id_valido};

/// Perfis em que uma correção procura o valor ruim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfilAlvo {
    /// O perfil global (base) do driver.
    Global,
    /// Os perfis existentes dos jogos instalados; o app não cria perfil para
    /// corrigir.
    Jogos,
}

/// Valor gravado que faz mal. Compara o valor já com a máscara.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuimDriver {
    /// Um destes.
    Igual(Vec<u32>),
    /// Menor que este.
    MenorQue(u32),
    /// Qualquer um que não este.
    DiferenteDe(u32),
    /// Diferente do predefinido da NVIDIA para aquele perfil; onde não há
    /// predefinido, deste padrão do driver.
    DiferenteDaFabrica(u32),
}

/// Uma setting que a correção mexe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingCorrigida {
    /// Nome no catálogo.
    pub nome: String,
    /// ID DRS.
    pub id: u32,
}

/// Correção validada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrecaoDriver {
    pub id: String,
    pub descricao: String,
    pub perfis: Vec<PerfilAlvo>,
    /// A setting cujo valor decide.
    pub setting: SettingCorrigida,
    pub ruim: RuimDriver,
    /// Bits do valor que a condição olha.
    pub mascara: u32,
    /// `None` = remove o valor gravado (volta à fábrica).
    pub gravar: Option<u32>,
    /// Settings que formam um conjunto com [`CorrecaoDriver::setting`]: quando
    /// ela é corrigida, o que alguém gravou nestas, no mesmo perfil, também é
    /// removido.
    pub junto: Vec<SettingCorrigida>,
    pub motivo: String,
    pub evidencia: String,
}

impl CorrecaoDriver {
    pub fn alcanca(&self, perfil: PerfilAlvo) -> bool {
        self.perfis.contains(&perfil)
    }

    /// Este valor gravado faz mal? `fabrica` = predefinido da NVIDIA no perfil.
    pub fn faz_mal(&self, atual: u32, fabrica: Option<u32>) -> bool {
        let v = atual & self.mascara;
        match &self.ruim {
            RuimDriver::Igual(l) => l.contains(&v),
            RuimDriver::MenorQue(m) => v < *m,
            RuimDriver::DiferenteDe(x) => v != *x,
            RuimDriver::DiferenteDaFabrica(padrao) => {
                v != fabrica.unwrap_or(*padrao) & self.mascara
            }
        }
    }

    /// IDs que a correção pode mexer.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.settings().map(|s| s.id)
    }

    fn settings(&self) -> impl Iterator<Item = &SettingCorrigida> {
        iter::once(&self.setting).chain(&self.junto)
    }
}

/// `[[correcao]]` como está no TOML.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CorrecaoBruta {
    pub(crate) id: String,
    descricao: String,
    perfis: Vec<PerfilAlvo>,
    setting: String,
    ruim: RuimDriver,
    #[serde(default)]
    mascara: Option<u32>,
    /// Nome de um valor do catálogo; sem ele, remove o gravado.
    #[serde(default)]
    gravar: Option<String>,
    #[serde(default)]
    junto: Vec<String>,
    motivo: String,
    evidencia: String,
}

/// Valida uma correção contra o catálogo.
pub(crate) fn validar(
    catalogo: &Catalogo,
    arquivo: &str,
    b: CorrecaoBruta,
    erros: &mut Vec<ErroRegra>,
) -> Option<CorrecaoDriver> {
    let inicio = erros.len();
    let id = b.id.clone();
    let erro = |mensagem: String| ErroRegra::CorrecaoInvalida {
        correcao: id.clone(),
        mensagem,
    };
    if !id_valido(&id) {
        erros.push(ErroRegra::IdInvalido {
            arquivo: arquivo.to_owned(),
            id: id.clone(),
        });
    }
    for (campo, valor) in [
        ("descricao", &b.descricao),
        ("motivo", &b.motivo),
        ("evidencia", &b.evidencia),
    ] {
        if valor.trim().is_empty() {
            erros.push(ErroRegra::CampoVazio {
                regra: id.clone(),
                campo,
            });
        }
    }
    if b.perfis.is_empty() || b.perfis.iter().collect::<BTreeSet<_>>().len() != b.perfis.len() {
        erros.push(erro("`perfis` precisa de itens, sem repetir".into()));
    }
    if matches!(&b.ruim, RuimDriver::Igual(l) if l.is_empty()) {
        erros.push(erro("`ruim.igual` não pode ser lista vazia".into()));
    }
    let mascara = b.mascara.unwrap_or(u32::MAX);
    if mascara == 0 {
        erros.push(erro("`mascara` não pode ser 0".into()));
    }

    let mut vistas = BTreeSet::new();
    let mut settings = Vec::new();
    for nome in iter::once(&b.setting).chain(&b.junto) {
        let Some(def) = catalogo.get(nome) else {
            erros.push(ErroRegra::SettingDesconhecida {
                regra: id.clone(),
                setting: nome.clone(),
            });
            continue;
        };
        if catalogo.eh_sistema(nome) {
            erros.push(erro(format!("\"{nome}\" não é uma setting do driver")));
        }
        // A preferência grava o valor dela: a correção brigaria com ela.
        if !def.governada_por.is_empty() {
            erros.push(erro(format!("\"{nome}\" é governada por preferência")));
        }
        if !vistas.insert(nome) {
            erros.push(erro(format!("\"{nome}\" repetida")));
        }
        settings.push(SettingCorrigida {
            nome: nome.clone(),
            id: def.id,
        });
    }

    let gravar = b.gravar.as_ref().and_then(|nome| {
        let v = catalogo
            .get(&b.setting)
            .and_then(|d| d.valores.get(nome))
            .copied();
        if v.is_none() {
            erros.push(erro(format!(
                "`gravar` = \"{nome}\" não é um valor de \"{}\"",
                b.setting
            )));
        }
        v
    });
    if b.gravar.is_some() && matches!(b.ruim, RuimDriver::DiferenteDaFabrica(_)) {
        erros.push(erro(
            "`diferente_da_fabrica` só remove: a fábrica varia por perfil".into(),
        ));
    }

    if erros.len() > inicio || settings.is_empty() {
        return None;
    }
    let setting = settings.remove(0);
    let c = CorrecaoDriver {
        id,
        descricao: b.descricao,
        perfis: b.perfis,
        setting,
        ruim: b.ruim,
        mascara,
        gravar,
        junto: settings,
        motivo: b.motivo,
        evidencia: b.evidencia,
    };
    // Gravar um valor ruim faria o app corrigir sem parar.
    if gravar.is_some_and(|v| c.faz_mal(v, None)) {
        erros.push(ErroRegra::CorrecaoInvalida {
            correcao: c.id,
            mensagem: "o valor de `gravar` está entre os ruins".into(),
        });
        return None;
    }
    Some(c)
}

/// Duas coisas não mandam no mesmo (tipo de perfil, setting): nem uma regra que
/// grava e uma correção, nem duas correções decidindo pela mesma setting.
pub(crate) fn conferir_conflitos(
    correcoes: &[CorrecaoDriver],
    regras: &[Rule],
    erros: &mut Vec<ErroRegra>,
) {
    for (i, c) in correcoes.iter().enumerate() {
        let erro = |mensagem: String| ErroRegra::CorrecaoInvalida {
            correcao: c.id.clone(),
            mensagem,
        };
        for &perfil in &c.perfis {
            let escopo = match perfil {
                PerfilAlvo::Global => Escopo::Global,
                PerfilAlvo::Jogos => Escopo::PorJogo,
            };
            for s in c.settings() {
                if let Some(r) = regras
                    .iter()
                    .find(|r| r.escopo == escopo && r.aplicar.contains_key(&s.nome))
                {
                    erros.push(erro(format!(
                        "a regra \"{}\" já grava \"{}\" no mesmo tipo de perfil",
                        r.id, s.nome
                    )));
                }
            }
            if let Some(o) = correcoes[..i]
                .iter()
                .find(|o| o.setting.id == c.setting.id && o.alcanca(perfil))
            {
                erros.push(erro(format!(
                    "a correção \"{}\" já decide por \"{}\"",
                    o.id, c.setting.nome
                )));
            }
        }
    }
}

//! Plano de configuração: conjunto ordenado e auditável de alterações
//! (setting, ID DRS, valor novo, origem e explicação). O valor anterior é
//! preenchido pelo motor ao ler o estado real do driver.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::nucleo::explicacao::ResumoJogo;
use crate::nucleo::preferences::Alvo;

/// De onde veio uma mudança.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origem {
    /// Regra comum.
    Regra { id: String },
    /// Preferência do usuário: aplicada diretamente (`regra = None`, ex.:
    /// `limite_fps`) ou traduzida em settings por uma regra condicionada a
    /// ela.
    Preferencia {
        preferencia: String,
        regra: Option<String>,
    },
}

impl Origem {
    /// Id da regra, se houver.
    pub fn regra(&self) -> Option<&str> {
        match self {
            Self::Regra { id } => Some(id),
            Self::Preferencia { regra, .. } => regra.as_deref(),
        }
    }
}

/// Uma alteração de setting num alvo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingChange {
    /// Nome simbólico (catálogo).
    pub setting: String,
    /// ID DRS.
    pub id: u32,
    pub valor: u32,
    /// Nome do valor no catálogo, quando for um valor nomeado.
    pub valor_nome: Option<String>,
    /// Preenchido pelo motor ao ler o driver; o avaliador deixa `None`.
    pub valor_anterior: Option<u32>,
    pub origem: Origem,
    /// Texto em pt-BR para a UI: o porquê da mudança.
    pub explicacao: String,
}

/// Algo que ficou fora do plano, com o motivo (auditoria).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Descarte {
    /// Regra descartada (`None` para uma preferência direta).
    pub regra: Option<String>,
    pub alvo: Alvo,
    /// Setting afetada, quando o descarte é por setting.
    pub setting: Option<String>,
    pub motivo: String,
}

/// Resultado do avaliador.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Plan {
    /// Mudanças no perfil global, ordenadas por setting.
    pub global: Vec<SettingChange>,
    /// Mudanças por jogo (`GameFacts::id`), ordenadas por setting.
    pub por_jogo: BTreeMap<String, Vec<SettingChange>>,
    /// Ajustes do Windows globais (`[[sistema]]` do catálogo), ordenados por
    /// setting. `id` vem 0.
    #[serde(default)]
    pub sistema_global: Vec<SettingChange>,
    /// Ajustes do Windows por jogo (`GameFacts::id`).
    #[serde(default)]
    pub sistema_por_jogo: BTreeMap<String, Vec<SettingChange>>,
    /// Regras ou mudanças descartadas (conflito, valor fora da faixa etc.).
    pub descartes: Vec<Descarte>,
    /// Explicação por jogo (`GameFacts::id`): regras aplicadas, não
    /// aplicadas com o motivo, e settings herdadas do global. Todo jogo
    /// avaliado tem uma entrada.
    #[serde(default)]
    pub resumos: BTreeMap<String, ResumoJogo>,
}

impl Plan {
    /// Mudanças do driver de um alvo.
    pub fn mudancas(&self, alvo: &Alvo) -> &[SettingChange] {
        match alvo {
            Alvo::Global => &self.global,
            Alvo::Jogo(id) => self.por_jogo.get(id).map_or(&[], Vec::as_slice),
        }
    }

    /// Busca a mudança de uma setting num alvo.
    pub fn mudanca(&self, alvo: &Alvo, setting: &str) -> Option<&SettingChange> {
        self.mudancas(alvo).iter().find(|m| m.setting == setting)
    }

    /// Ajustes do Windows de um alvo.
    pub fn sistema(&self, alvo: &Alvo) -> &[SettingChange] {
        match alvo {
            Alvo::Global => &self.sistema_global,
            Alvo::Jogo(id) => self.sistema_por_jogo.get(id).map_or(&[], Vec::as_slice),
        }
    }

    /// Verdadeiro se o plano não altera nada.
    pub fn vazio(&self) -> bool {
        self.global.is_empty()
            && self.por_jogo.values().all(Vec::is_empty)
            && self.sistema_global.is_empty()
            && self.sistema_por_jogo.values().all(Vec::is_empty)
    }
}

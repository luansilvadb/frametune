//! Preferências do usuário: limite de FPS.
//!
//! Não há teto de qualidade visual: o FrameTune é feito para quem nunca troca
//! FPS, frametime ou latência por qualidade, então toda regra estável entra,
//! qualquer que seja o impacto visual.

use serde::{Deserialize, Serialize};

/// Gera um enum sem dados a partir de uma única lista `Variante => "nome"`,
/// com itens internos derivados dela, na ordem da lista:
///
/// - `VARIANTES`: todas as variantes;
/// - `NOMES_VARIANTES`: os nomes;
/// - `nome_variante(self)`: variante para nome;
/// - `de_nome_variante(nome)`: nome para variante.
///
/// A API pública de cada enum continua escrita à mão (com a sua própria
/// documentação) e só delega a esses itens. Atributos do enum e das variantes
/// (derives, serde, docs, `#[default]`) passam intactos.
macro_rules! enum_nomeado {
    (
        $(#[$meta:meta])*
        $vis:vis enum $tipo:ident {
            $(
                $(#[$meta_var:meta])*
                $var:ident => $nome:literal
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis enum $tipo {
            $(
                $(#[$meta_var])*
                $var,
            )+
        }

        #[allow(dead_code)]
        impl $tipo {
            /// Todas as variantes, na ordem da declaração.
            pub(crate) const VARIANTES: [Self; [$($nome),+].len()] = [$(Self::$var),+];

            /// Nomes das variantes, na ordem da declaração.
            pub(crate) const NOMES_VARIANTES: [&'static str; [$($nome),+].len()] = [$($nome),+];

            /// Nome da variante.
            pub(crate) const fn nome_variante(self) -> &'static str {
                match self {
                    $(Self::$var => $nome,)+
                }
            }

            /// Variante pelo nome exato.
            pub(crate) fn de_nome_variante(nome: &str) -> Option<Self> {
                match nome {
                    $($nome => Some(Self::$var),)+
                    _ => None,
                }
            }
        }
    };
}

pub(crate) use enum_nomeado;

/// Onde uma setting é gravada: perfil global ou perfil de um jogo.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Alvo {
    Global,
    /// Identificador do jogo (`GameFacts::id`).
    Jogo(String),
}

/// Preferências do usuário.
///
/// Campos de versões anteriores (`qualidade`, `sincronismo`) são ignorados ao
/// carregar o estado.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Preferences {
    /// Limite global de FPS escolhido pelo usuário; `None` = automático.
    pub limite_fps: Option<u32>,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn estado_antigo_com_qualidade_e_sincronismo_carrega() {
        for qualidade in ["Desempenho", "Equilibrado", "Fidelidade"] {
            let json =
                format!(r#"{{"sincronismo":"GSync","qualidade":"{qualidade}","limite_fps":141}}"#);
            let p: Preferences = serde_json::from_str(&json).unwrap();
            assert_eq!(p.limite_fps, Some(141));
        }
    }
}

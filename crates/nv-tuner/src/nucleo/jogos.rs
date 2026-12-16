//! Base curada de jogos competitivos (`regras/jogos.toml`, spec competitivo
//! §7.3).
//!
//! A base casa um jogo detectado por nome de executável e, quando houver,
//! AppID da Steam; fornece fatos curados (Reflex, limitador nativo,
//! anticheat) e códigos de orientação.
//! O núcleo não gera texto: as orientações são só códigos, traduzidos na UI.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::nucleo::preferences::enum_nomeado;

/// Conteúdo de `regras/jogos.toml`, embutido no binário.
pub const JOGOS_TOML: &str = include_str!("../../../../regras/jogos.toml");

/// Versão de schema aceita em `regras/jogos.toml`.
pub const VERSAO_SCHEMA_JOGOS: u32 = 3;

/// Identificador kebab-case de um jogo da base.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdJogo(String);

impl IdJogo {
    /// O id como texto.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IdJogo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Anticheat declarado na base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anticheat {
    Vac,
    Vanguard,
    Eac,
    Battleye,
    EacBattleye,
    /// Easy Anti-Cheat mais Denuvo Anti-Cheat.
    EacDenuvo,
    /// EA Javelin.
    Javelin,
    Ricochet,
    Blizzard,
    Netease,
    Proprio,
}

enum_nomeado! {
    /// Código de orientação por jogo (texto em `textos.rs`, fora do núcleo).
    /// Só entra código de dica que passou na régua de pesquisa
    /// (`regras/README.md`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Orientacao {
        ReflexOn => "reflex_on",
    }
}

impl Orientacao {
    /// Todos os códigos conhecidos.
    pub const TODAS: [Self; 1] = Self::VARIANTES;

    /// Código usado no TOML e no IPC.
    pub const fn codigo(self) -> &'static str {
        self.nome_variante()
    }
}

/// Um jogo da base curada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JogoCurado {
    pub id: IdJogo,
    pub nome: String,
    pub executaveis: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_appid: Option<u32>,
    pub reflex: bool,
    pub limitador_nativo: bool,
    pub anticheat: Anticheat,
    pub anticheat_kernel: bool,
    #[serde(default)]
    pub processos_protegidos: Vec<String>,
    #[serde(default)]
    pub orientacoes: Vec<Orientacao>,
    pub evidencia: String,
}

impl JogoCurado {
    /// `true` se `exe` (nome ou caminho) é um dos executáveis do jogo, sem
    /// diferenciar maiúsculas.
    pub fn tem_executavel(&self, exe: &str) -> bool {
        let nome = nome_arquivo(exe);
        let chave = chave_exe(nome);
        self.executaveis
            .iter()
            .any(|e| e.eq_ignore_ascii_case(nome) || chave_exe(e) == chave)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArquivoJogos {
    versao_schema: u32,
    #[serde(default)]
    jogo: Vec<JogoCurado>,
}

/// Um erro de carga ou validação da base de jogos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroJogo {
    /// TOML malformado, campo desconhecido/ausente ou código desconhecido.
    Toml {
        arquivo: String,
        mensagem: String,
    },
    VersaoSchema {
        arquivo: String,
        encontrada: u32,
    },
    IdInvalido {
        id: String,
    },
    IdDuplicado {
        id: String,
    },
    CampoVazio {
        jogo: String,
        campo: &'static str,
    },
    /// O mesmo executável aparece duas vezes (no jogo ou na base).
    ExecutavelDuplicado {
        jogo: String,
        exe: String,
    },
    OrientacaoRepetida {
        jogo: String,
        orientacao: Orientacao,
    },
}

impl fmt::Display for ErroJogo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Toml { arquivo, mensagem } => write!(f, "{arquivo}: TOML inválido: {mensagem}"),
            Self::VersaoSchema {
                arquivo,
                encontrada,
            } => write!(
                f,
                "{arquivo}: versao_schema {encontrada} não suportada (esperado {VERSAO_SCHEMA_JOGOS})"
            ),
            Self::IdInvalido { id } => write!(
                f,
                "id de jogo \"{id}\" inválido (use kebab-case: a-z, 0-9, -)"
            ),
            Self::IdDuplicado { id } => write!(f, "id de jogo \"{id}\" duplicado"),
            Self::CampoVazio { jogo, campo } => {
                write!(f, "jogo \"{jogo}\": campo `{campo}` não pode ser vazio")
            }
            Self::ExecutavelDuplicado { jogo, exe } => {
                write!(f, "jogo \"{jogo}\": executável \"{exe}\" repetido na base")
            }
            Self::OrientacaoRepetida { jogo, orientacao } => write!(
                f,
                "jogo \"{jogo}\": orientação \"{}\" repetida",
                orientacao.codigo()
            ),
        }
    }
}

/// Lista de erros (a carga reporta todos de uma vez).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrosJogos(pub Vec<ErroJogo>);

impl fmt::Display for ErrosJogos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, e) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{e}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ErrosJogos {}

/// Base curada validada.
#[derive(Clone)]
pub struct BaseJogos {
    jogos: Vec<JogoCurado>,
    /// Derivado de `jogos`; fora de `Debug` e `PartialEq`.
    indices: Indices,
}

/// Índices montados uma vez na construção da base (ela é imutável).
#[derive(Clone, Default)]
struct Indices {
    /// Exe em [`chave_exe`] -> posições em `jogos`, em ordem crescente.
    por_exe: HashMap<String, Vec<usize>>,
    /// Id -> primeira posição com esse id.
    por_id: HashMap<String, usize>,
    /// AppID da Steam -> posições em `jogos`, em ordem crescente.
    por_appid: HashMap<u32, Vec<usize>>,
    /// Resultado de [`BaseJogos::processos_vigiados`].
    vigiados: BTreeSet<String>,
}

impl Indices {
    fn montar(jogos: &[JogoCurado]) -> Self {
        let mut ind = Self::default();
        for (i, j) in jogos.iter().enumerate() {
            ind.por_id.entry(j.id.as_str().to_owned()).or_insert(i);
            for exe in &j.executaveis {
                let lista = ind.por_exe.entry(chave_exe(exe)).or_default();
                if lista.last() != Some(&i) {
                    lista.push(i);
                }
            }
            if let Some(appid) = j.steam_appid {
                ind.por_appid.entry(appid).or_default().push(i);
            }
            ind.vigiados.extend(
                j.executaveis
                    .iter()
                    .chain(&j.processos_protegidos)
                    .map(|p| p.to_lowercase()),
            );
        }
        ind
    }
}

impl fmt::Debug for BaseJogos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BaseJogos")
            .field("jogos", &self.jogos)
            .finish()
    }
}

impl PartialEq for BaseJogos {
    fn eq(&self, outra: &Self) -> bool {
        self.jogos == outra.jogos
    }
}

impl Eq for BaseJogos {}

impl BaseJogos {
    fn nova(jogos: Vec<JogoCurado>) -> Self {
        let indices = Indices::montar(&jogos);
        Self { jogos, indices }
    }

    /// Base embutida (`regras/jogos.toml`).
    /// O parse e a validação rodam uma vez por processo; cada chamada devolve um clone.
    pub fn embutida() -> Result<Self, ErrosJogos> {
        static CACHE: std::sync::OnceLock<Result<BaseJogos, ErrosJogos>> =
            std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| Self::from_toml("jogos.toml", JOGOS_TOML))
            .clone()
    }

    /// Carrega e valida a base a partir do texto. Retorna todos os erros.
    pub fn from_toml(arquivo: &str, conteudo: &str) -> Result<Self, ErrosJogos> {
        let bruto: ArquivoJogos = toml::from_str(conteudo).map_err(|e| {
            ErrosJogos(vec![ErroJogo::Toml {
                arquivo: arquivo.to_owned(),
                mensagem: e.to_string(),
            }])
        })?;
        let mut erros = Vec::new();
        if bruto.versao_schema != VERSAO_SCHEMA_JOGOS {
            erros.push(ErroJogo::VersaoSchema {
                arquivo: arquivo.to_owned(),
                encontrada: bruto.versao_schema,
            });
        }
        let mut ids = BTreeSet::new();
        let mut exes = BTreeSet::new();
        for j in &bruto.jogo {
            validar(j, &mut ids, &mut exes, &mut erros);
        }
        if erros.is_empty() {
            Ok(Self::nova(bruto.jogo))
        } else {
            Err(ErrosJogos(erros))
        }
    }

    /// Todos os jogos, na ordem do arquivo.
    pub fn jogos(&self) -> &[JogoCurado] {
        &self.jogos
    }

    /// Jogo pelo id.
    pub fn jogo(&self, id: &str) -> Option<&JogoCurado> {
        self.indices.por_id.get(id).map(|&i| &self.jogos[i])
    }

    /// Jogos com o AppID da Steam informado, na ordem da base.
    pub fn jogos_por_appid(&self, steam_appid: u32) -> impl Iterator<Item = &JogoCurado> {
        self.indices
            .por_appid
            .get(&steam_appid)
            .into_iter()
            .flatten()
            .map(|&i| &self.jogos[i])
    }

    /// Jogo da base para um exe detectado (nome ou caminho; sem diferenciar
    /// maiúsculas). Se o jogo curado tem `steam_appid` e o chamador informou
    /// um AppID diferente, não casa.
    pub fn casar(&self, exe: &str, steam_appid: Option<u32>) -> Option<&JogoCurado> {
        let candidatos = self.indices.por_exe.get(&chave_exe(nome_arquivo(exe)))?;
        candidatos
            .iter()
            .map(|&i| &self.jogos[i])
            .find(|j| match (j.steam_appid, steam_appid) {
                (Some(curado), Some(informado)) => curado == informado,
                _ => true,
            })
    }

    /// Executáveis e `processos_protegidos` de todos os jogos, em minúsculas,
    /// para vigiar jogos em execução.
    pub fn processos_vigiados(&self) -> BTreeSet<String> {
        self.indices.vigiados.clone()
    }

    /// Como [`BaseJogos::processos_vigiados`], sem copiar o conjunto.
    pub fn processos_vigiados_ref(&self) -> &BTreeSet<String> {
        &self.indices.vigiados
    }

    /// Base sem nenhum jogo (todo jogo fica fora da base).
    pub fn vazia() -> Self {
        Self::nova(Vec::new())
    }
}

fn validar(
    j: &JogoCurado,
    ids: &mut BTreeSet<String>,
    exes: &mut BTreeSet<String>,
    erros: &mut Vec<ErroJogo>,
) {
    let id = j.id.as_str();
    if !id_valido(id) {
        erros.push(ErroJogo::IdInvalido { id: id.to_owned() });
    }
    if !ids.insert(id.to_owned()) {
        erros.push(ErroJogo::IdDuplicado { id: id.to_owned() });
    }
    let vazio = |campo| ErroJogo::CampoVazio {
        jogo: id.to_owned(),
        campo,
    };
    if j.nome.trim().is_empty() {
        erros.push(vazio("nome"));
    }
    if j.evidencia.trim().is_empty() {
        erros.push(vazio("evidencia"));
    }
    if j.executaveis.is_empty() {
        erros.push(vazio("executaveis"));
    }
    for exe in &j.executaveis {
        if exe.trim().is_empty() {
            erros.push(vazio("executaveis"));
        } else if !exes.insert(exe.to_lowercase()) {
            erros.push(ErroJogo::ExecutavelDuplicado {
                jogo: id.to_owned(),
                exe: exe.clone(),
            });
        }
    }
    if j.processos_protegidos.iter().any(|p| p.trim().is_empty()) {
        erros.push(vazio("processos_protegidos"));
    }
    let mut vistas = BTreeSet::new();
    for &o in &j.orientacoes {
        if !vistas.insert(o) {
            erros.push(ErroJogo::OrientacaoRepetida {
                jogo: id.to_owned(),
                orientacao: o,
            });
        }
    }
}

fn id_valido(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-'))
        && !id.ends_with('-')
        && !id.contains("--")
}

fn nome_arquivo(exe: &str) -> &str {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe)
}

/// Chave de comparação de executáveis sem diferenciar maiúsculas. A regra
/// antiga, `eq_ignore_ascii_case || to_lowercase ==`, equivale a comparar
/// esta chave: se dois nomes diferem só na caixa ASCII, os demais caracteres
/// são idênticos e `to_lowercase` dá o mesmo resultado nos dois.
fn chave_exe(exe: &str) -> String {
    exe.to_lowercase()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn base() -> BaseJogos {
        BaseJogos::embutida().unwrap_or_else(|e| panic!("{e}"))
    }

    fn jogo_toml(id: &str, extra: &str) -> String {
        format!(
            r#"versao_schema = 3

[[jogo]]
id = "{id}"
nome = "Teste"
executaveis = ["teste.exe"]
reflex = true
limitador_nativo = true
anticheat = "vac"
anticheat_kernel = false
evidencia = "teste"
{extra}
"#
        )
    }

    #[test]
    fn processos_vigiados_juntam_exes_e_protegidos() {
        let toml = jogo_toml("a", r#"processos_protegidos = ["Protegido.exe"]"#);
        let b = BaseJogos::from_toml("t", &toml).unwrap();
        let v = b.processos_vigiados();
        assert_eq!(
            v.into_iter().collect::<Vec<_>>(),
            ["protegido.exe", "teste.exe"]
        );
        let real = base().processos_vigiados();
        assert!(real.contains("cs2.exe"));
        assert!(real.contains("league of legends.exe"));
        assert!(!real.contains("vgc.exe"));
    }

    #[test]
    fn dica_reflex_on_so_e_sempre_em_jogo_com_reflex() {
        for j in base().jogos() {
            let esperado: &[Orientacao] = if j.reflex {
                &[Orientacao::ReflexOn]
            } else {
                &[]
            };
            assert_eq!(j.orientacoes, esperado, "{}", j.id);
        }
    }

    #[test]
    fn fatos_conferidos_nos_relatorios() {
        let b = base();
        let jogo = |id| b.jogo(id).unwrap_or_else(|| panic!("{id}"));
        assert!(jogo("dota2").reflex);
        assert!(!jogo("pubg").reflex);
        for (id, anticheat, kernel) in [
            ("apex", Anticheat::Javelin, true),
            ("the-finals", Anticheat::EacDenuvo, true),
            ("deadlock", Anticheat::Proprio, false),
        ] {
            let j = jogo(id);
            assert_eq!(
                (j.anticheat, j.anticheat_kernel),
                (anticheat, kernel),
                "{id}"
            );
        }
    }
}

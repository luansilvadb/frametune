//! Catálogo de settings simbólicas: nome estável usado pelas regras →
//! ID DRS (`u32`) e valores nomeados. Carregado de `regras/settings.toml`.
//!
//! Além das settings do driver (`[[setting]]`), há ajustes do Windows
//! (`[[sistema]]`): um valor no registro, DWORD ou item `nome=valor;` dentro
//! de um REG_SZ. Só os valores de [`CHAVES_PERMITIDAS`] são aceitos. Com
//! `ruim`, o ajuste só corrige ([`Correcao`]).
//!
//! Os ajustes do Windows que não são um valor do registro (`[[ambiente]]`:
//! energia, boot, arquivo de paginação) são os de [`AlvoAmbiente`], cada um com
//! a sua noção de valor ruim no motor.
//!
//! O catálogo é também a lista permitida: uma regra só pode referenciar
//! settings que estão nele.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::nucleo::carga;
use crate::nucleo::rules::{ErroRegra, ErrosRegras};

/// Preferência do usuário que governa uma setting. Regras só podem mexer
/// numa setting governada se forem condicionadas a essa preferência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreferenciaGovernante {
    /// `Preferences::limite_fps` (condição `quando.limite_fps_definido`).
    LimiteFps,
}

impl fmt::Display for PreferenciaGovernante {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LimiteFps => "limite_fps",
        })
    }
}

/// Faixa de valores numéricos aceitos (inclusiva), além dos nomeados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Faixa {
    pub min: u32,
    pub max: u32,
}

impl Faixa {
    pub const fn contem(self, v: u32) -> bool {
        v >= self.min && v <= self.max
    }
}

/// Raiz do registro de um ajuste do Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Raiz {
    /// `HKEY_LOCAL_MACHINE`: vale para a máquina; a tarefa do logon grava.
    Hklm,
    /// `HKEY_CURRENT_USER`: só a janela, na sessão do usuário, grava.
    Hkcu,
}

/// Marcador do executável do jogo na chave de um ajuste por jogo.
pub const MARCADOR_EXE: &str = "{exe}";

/// Classe de vídeo do Windows: cada adaptador tem a sua subchave (`0000`,
/// `0001`…), que muda de máquina para máquina.
pub const CHAVE_CLASSE_VIDEO: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// Marcador, na chave, da subchave de um adaptador NVIDIA em
/// [`CHAVE_CLASSE_VIDEO`]: o ajuste vale em cada um deles.
pub const MARCADOR_GPU_NVIDIA: &str = "{gpu_nvidia}";

/// Chave do HAGS. Guarda outros valores do sistema de vídeo (VRR, por
/// exemplo): além de [`VALOR_HAGS`], só os do TDR são permitidos.
pub const CHAVE_HAGS: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";

/// HAGS pedido para o próximo boot: 1 desligado, 2 ligado, ausente = o padrão
/// do Windows.
pub const VALOR_HAGS: &str = "HwSchMode";

/// Lugares do registro que um ajuste do Windows pode usar (lista permitida):
/// raiz, chave e nome do valor.
pub const CHAVES_PERMITIDAS: &[(Raiz, &str, &str)] = &[
    // Prioridade de CPU do executável do jogo.
    (
        Raiz::Hklm,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions",
        "CpuPriorityClass",
    ),
    (Raiz::Hklm, CHAVE_HAGS, VALOR_HAGS),
    // Recuperação da GPU travada (TDR).
    (Raiz::Hklm, CHAVE_HAGS, "TdrLevel"),
    (Raiz::Hklm, CHAVE_HAGS, "TdrDelay"),
    (Raiz::Hklm, CHAVE_HAGS, "TdrDdiDelay"),
    // Preempção da GPU.
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Scheduler",
        "EnablePreemption",
    ),
    // DPCs em thread.
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel",
        "ThreadDpcEnable",
    ),
    // TRIM.
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Control\FileSystem",
        "DisableDeleteNotification",
    ),
    // Filas de dados do mouse e do teclado.
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Services\mouclass\Parameters",
        "MouseDataQueueSize",
    ),
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Services\kbdclass\Parameters",
        "KeyboardDataQueueSize",
    ),
    // Modo de Jogo.
    (
        Raiz::Hkcu,
        r"Software\Microsoft\GameBar",
        "AutoGameModeEnabled",
    ),
    // Otimizações para jogos em janela.
    (
        Raiz::Hkcu,
        r"Software\Microsoft\DirectX\UserGpuPreferences",
        "DirectXUserGlobalSettings",
    ),
    // Trava do primeiro plano.
    (
        Raiz::Hkcu,
        r"Control Panel\Desktop",
        "ForegroundLockTimeout",
    ),
    // P-States dinâmicos, no adaptador NVIDIA.
    (
        Raiz::Hklm,
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\{gpu_nvidia}",
        "DisableDynamicPstate",
    ),
];

/// Valor atual que faz mal (`ruim` no catálogo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ruim {
    /// Um destes.
    Igual(Vec<u32>),
    /// Menor que este.
    MenorQue(u32),
}

impl Ruim {
    pub fn pega(&self, v: u32) -> bool {
        match self {
            Self::Igual(l) => l.contains(&v),
            Self::MenorQue(m) => v < *m,
        }
    }
}

/// Ajuste que só corrige: o app age apenas com o valor atual ruim. Ausente, ou
/// outro valor, fica como está.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correcao {
    pub ruim: Ruim,
    /// Apaga o valor (ausente = padrão do Windows) em vez de gravar o da regra.
    pub apagar: bool,
}

/// Onde um ajuste do Windows fica no registro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefRegistro {
    pub raiz: Raiz,
    /// Chave; com [`MARCADOR_EXE`] nos ajustes por jogo, e
    /// [`MARCADOR_GPU_NVIDIA`] nos do adaptador de vídeo.
    pub chave: String,
    /// Nome do valor.
    pub valor: String,
    /// Item `nome=valor;` dentro de um REG_SZ; `None` = o valor é um DWORD.
    pub item: Option<String>,
    /// Vale por executável de jogo (regras `por_jogo`); senão, global.
    pub por_jogo: bool,
    /// `None` = grava sempre que o valor atual for diferente.
    pub correcao: Option<Correcao>,
}

/// Ajustes do Windows fora do formato de um valor do registro. Todos só
/// corrigem o que faz mal ([`crate::motor::ambiente`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlvoAmbiente {
    /// Estados ociosos da CPU desligados no plano ativo (`IDLEDISABLE`).
    CpuOcioso,
    /// Estacionamento de núcleos desligado no plano ativo (`CPMINCORES`).
    EstacionamentoDeNucleos,
    /// Plano fora do Equilibrado num AMD X3D de dois CCDs.
    PlanoX3d,
    /// HPET forçado no BCD (`useplatformclock`).
    RelogioDePlataforma,
    /// Tick de plataforma forçado no BCD (`useplatformtick`).
    TickDePlataforma,
    /// Tick dinâmico desligado no BCD (`disabledynamictick`).
    TickDinamico,
    /// Nenhum arquivo de paginação configurado.
    ArquivoDePaginacao,
}

/// Definição de uma setting do catálogo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefSetting {
    /// Nome simbólico (`snake_case`), chave usada em `aplicar`.
    pub nome: String,
    /// ID DRS (0 nos ajustes do Windows).
    pub id: u32,
    /// Nome original (NPI/driver) e observações.
    pub descricao: String,
    /// Valores nomeados (`nome = valor`).
    #[serde(default)]
    pub valores: BTreeMap<String, u32>,
    /// Valores numéricos livres aceitos (ex.: limite de FPS).
    #[serde(default)]
    pub faixa: Option<Faixa>,
    /// Preferências que governam esta setting.
    #[serde(default)]
    pub governada_por: Vec<PreferenciaGovernante>,
    /// Ajuste do Windows (`[[sistema]]`): onde fica no registro. `None` =
    /// setting do driver.
    #[serde(skip)]
    pub registro: Option<DefRegistro>,
    /// Ajuste do Windows (`[[ambiente]]`). `None` nos outros.
    #[serde(skip)]
    pub ambiente: Option<AlvoAmbiente>,
}

/// `[[sistema]]` como está no TOML.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefSistemaBruto {
    nome: String,
    descricao: String,
    raiz: Raiz,
    chave: String,
    valor: String,
    #[serde(default)]
    item: Option<String>,
    #[serde(default)]
    por_jogo: bool,
    valores: BTreeMap<String, u32>,
    #[serde(default)]
    ruim: Option<Ruim>,
    #[serde(default)]
    apagar: bool,
}

/// `[[ambiente]]` como está no TOML. O único valor é `padrao`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefAmbienteBruto {
    nome: String,
    descricao: String,
    alvo: AlvoAmbiente,
}

impl DefSetting {
    /// É da lista de settings do driver (tem ID DRS)?
    fn eh_do_driver(&self) -> bool {
        self.registro.is_none() && self.ambiente.is_none()
    }

    /// Nome do valor, se for um dos nomeados.
    pub fn nome_do_valor(&self, valor: u32) -> Option<&str> {
        self.valores
            .iter()
            .find(|(_, v)| **v == valor)
            .map(|(n, _)| n.as_str())
    }

    /// Verdadeiro se o valor numérico é aceito (nomeado ou dentro da faixa).
    pub fn aceita(&self, valor: u32) -> bool {
        self.valores.values().any(|v| *v == valor) || self.faixa.is_some_and(|f| f.contem(valor))
    }

    /// Lista legível dos valores aceitos, para mensagens de erro.
    pub fn valores_aceitos(&self) -> String {
        let mut partes: Vec<String> = self.valores.keys().cloned().collect();
        if let Some(f) = self.faixa {
            partes.push(format!("números de {} a {}", f.min, f.max));
        }
        partes.join(", ")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArquivoCatalogo {
    versao_schema: u32,
    #[serde(default)]
    setting: Vec<DefSetting>,
    #[serde(default)]
    sistema: Vec<DefSistemaBruto>,
    #[serde(default)]
    ambiente: Vec<DefAmbienteBruto>,
}

impl carga::Versionado for ArquivoCatalogo {
    const VERSAO_SCHEMA: u32 = VERSAO_SCHEMA;

    fn versao_schema(&self) -> u32 {
        self.versao_schema
    }
}

/// Versão do formato de `settings.toml` e dos arquivos de regras.
pub const VERSAO_SCHEMA: u32 = 1;

/// Catálogo validado.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Catalogo {
    settings: BTreeMap<String, DefSetting>,
    /// Índice ID DRS → nome simbólico.
    nomes_por_id: BTreeMap<u32, String>,
}

impl Catalogo {
    /// Interpreta e valida o conteúdo de `settings.toml`.
    pub fn from_toml(arquivo: &str, conteudo: &str) -> Result<Self, ErrosRegras> {
        let lido =
            carga::ler::<ArquivoCatalogo>(arquivo, conteudo).map_err(|e| ErrosRegras(vec![e]))?;
        let bruto = lido.dados;
        let mut erros = Vec::new();
        if let Some(encontrada) = lido.versao_errada {
            erros.push(ErroRegra::VersaoSchema {
                arquivo: arquivo.to_owned(),
                encontrada,
            });
        }
        let mut settings = BTreeMap::new();
        let mut ids: BTreeMap<u32, String> = BTreeMap::new();
        for def in bruto.setting {
            let erro = |mensagem: String| ErroRegra::Catalogo {
                arquivo: arquivo.to_owned(),
                setting: def.nome.clone(),
                mensagem,
            };
            if !nome_valido(&def.nome) {
                erros.push(erro("nome deve ser snake_case (a-z, 0-9, _)".into()));
            }
            if def.valores.is_empty() && def.faixa.is_none() {
                erros.push(erro("precisa de `valores` ou `faixa`".into()));
            }
            if let Some(f) = def.faixa
                && f.min > f.max
            {
                erros.push(erro(format!(
                    "faixa inválida: min {} > max {}",
                    f.min, f.max
                )));
            }
            for nome in def.valores.keys() {
                if !nome_valido(nome) {
                    erros.push(erro(format!(
                        "nome de valor \"{nome}\" deve ser snake_case"
                    )));
                }
            }
            if let Some(outra) = ids.insert(def.id, def.nome.clone()) {
                erros.push(erro(format!(
                    "ID 0x{:08X} já usado pela setting \"{outra}\"",
                    def.id
                )));
            }
            if settings.contains_key(&def.nome) {
                erros.push(erro("nome duplicado".into()));
                continue;
            }
            settings.insert(def.nome.clone(), def);
        }
        for b in bruto.sistema {
            let erro = |mensagem: String| ErroRegra::Catalogo {
                arquivo: arquivo.to_owned(),
                setting: b.nome.clone(),
                mensagem,
            };
            if !nome_valido(&b.nome) {
                erros.push(erro("nome deve ser snake_case (a-z, 0-9, _)".into()));
            }
            if b.valores.is_empty() {
                erros.push(erro("precisa de `valores`".into()));
            }
            for nome in b.valores.keys() {
                if !nome_valido(nome) {
                    erros.push(erro(format!(
                        "nome de valor \"{nome}\" deve ser snake_case"
                    )));
                }
            }
            if !CHAVES_PERMITIDAS.iter().any(|(r, c, v)| {
                *r == b.raiz && c.eq_ignore_ascii_case(&b.chave) && v.eq_ignore_ascii_case(&b.valor)
            }) {
                erros.push(erro(format!(
                    "lugar fora da lista permitida: {:?}\\{}\\{}",
                    b.raiz, b.chave, b.valor
                )));
            }
            if b.chave.contains(MARCADOR_EXE) != b.por_jogo {
                erros.push(erro(format!(
                    "{MARCADOR_EXE} na chave e `por_jogo = true` andam juntos"
                )));
            }
            if b.valor.trim().is_empty()
                || b.valor.eq_ignore_ascii_case("Debugger")
                || b.item
                    .as_deref()
                    .is_some_and(|i| i.trim().is_empty() || i.contains([';', '=']))
            {
                erros.push(erro("valor ou item do registro inválido".into()));
            }
            if let Some(ruim) = &b.ruim {
                // Gravar um valor ruim faria o app corrigir sem parar.
                if let Some((nome, _)) = b.valores.iter().find(|(_, v)| ruim.pega(**v)) {
                    erros.push(erro(format!("o valor \"{nome}\" está entre os ruins")));
                }
            } else if b.apagar {
                erros.push(erro("`apagar` exige `ruim`".into()));
            }
            if b.apagar && b.item.is_some() {
                // Apagar levaria os outros itens junto.
                erros.push(erro("`apagar` não vale para um `item`".into()));
            }
            if settings.contains_key(&b.nome) {
                erros.push(erro("nome duplicado".into()));
                continue;
            }
            settings.insert(
                b.nome.clone(),
                DefSetting {
                    nome: b.nome,
                    id: 0,
                    descricao: b.descricao,
                    valores: b.valores,
                    faixa: None,
                    governada_por: Vec::new(),
                    registro: Some(DefRegistro {
                        raiz: b.raiz,
                        chave: b.chave,
                        valor: b.valor,
                        item: b.item,
                        por_jogo: b.por_jogo,
                        correcao: b.ruim.map(|ruim| Correcao {
                            ruim,
                            apagar: b.apagar,
                        }),
                    }),
                    ambiente: None,
                },
            );
        }
        let mut alvos = Vec::new();
        for b in bruto.ambiente {
            let erro = |mensagem: &str| ErroRegra::Catalogo {
                arquivo: arquivo.to_owned(),
                setting: b.nome.clone(),
                mensagem: mensagem.to_owned(),
            };
            if !nome_valido(&b.nome) {
                erros.push(erro("nome deve ser snake_case (a-z, 0-9, _)"));
            }
            // Dois nomes para o mesmo lugar brigariam pelo original.
            if alvos.contains(&b.alvo) {
                erros.push(erro("`alvo` já usado por outro ajuste"));
            }
            alvos.push(b.alvo);
            if settings.contains_key(&b.nome) {
                erros.push(erro("nome duplicado"));
                continue;
            }
            settings.insert(
                b.nome.clone(),
                DefSetting {
                    nome: b.nome,
                    id: 0,
                    descricao: b.descricao,
                    valores: BTreeMap::from([("padrao".to_owned(), 0)]),
                    faixa: None,
                    governada_por: Vec::new(),
                    registro: None,
                    ambiente: Some(b.alvo),
                },
            );
        }
        if erros.is_empty() {
            Ok(Self {
                settings,
                nomes_por_id: ids,
            })
        } else {
            Err(ErrosRegras(erros))
        }
    }

    /// Busca uma setting pelo nome simbólico.
    pub fn get(&self, nome: &str) -> Option<&DefSetting> {
        self.settings.get(nome)
    }

    /// Busca uma setting pelo ID DRS.
    pub fn por_id(&self, id: u32) -> Option<&DefSetting> {
        self.nomes_por_id
            .get(&id)
            .and_then(|n| self.settings.get(n))
    }

    /// Todas as settings, em ordem de nome.
    pub fn iter(&self) -> impl Iterator<Item = &DefSetting> {
        self.settings.values()
    }

    /// O nome é um ajuste do Windows (`[[sistema]]` ou `[[ambiente]]`)?
    pub fn eh_sistema(&self, nome: &str) -> bool {
        self.get(nome).is_some_and(|d| !d.eh_do_driver())
    }

    /// IDs DRS permitidos (lista permitida de gravação).
    pub fn ids_permitidos(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .settings
            .values()
            .filter(|d| d.eh_do_driver())
            .map(|d| d.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn len(&self) -> usize {
        self.settings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }
}

/// `snake_case` ASCII: começa com letra, só `a-z`, `0-9` e `_`.
pub(crate) fn nome_valido(nome: &str) -> bool {
    let mut chars = nome.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
}

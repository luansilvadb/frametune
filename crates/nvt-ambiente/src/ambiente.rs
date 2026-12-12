//! O ambiente de uma execução: fatos congelados, preparo do jogo de teste,
//! regras aplicadas pelo motor do `nv_tuner` e o Desfazer.
//!
//! Arquivos na pasta do ambiente (o medidor passa `local/medicao/ambiente/`):
//!
//! - `snapshot-antes.json`: DRS (e o registro que a base tocou) antes do
//!   preparo e de qualquer gravação;
//! - `ambiente.json`: fatos congelados, regras aplicadas (origem e sha) e o
//!   preparo do jogo de teste;
//! - `estado.json`: originais do driver e do Windows (formato do
//!   `nv_tuner::motor::Estado`);
//! - `settings.toml`: cópia do catálogo usado, para voltar com ele mesmo que
//!   `regras/` mude.
//!
//! Ordem: [`Ambiente::abrir`] → snapshot (na primeira gravação) →
//! [`Ambiente::preparar_jogo`] → [`Ambiente::aplicar`]. O Desfazer vai na
//! ordem inversa (candidato → regras → preparo), compara com o snapshot e só
//! então apaga os arquivos; o que não voltou fica registrado para a próxima
//! tentativa.

use std::path::{Path, PathBuf};

use nv_tuner::motor::sistema::{self, Sistema, SistemaReal};
use nv_tuner::motor::{self, DriverStore, DrsReal, Estado, JogoEntrada, Resultado, varredura};
use nv_tuner::nucleo::{self, Alvo, BaseJogos, Capabilities, Catalogo, ConjuntoRegras};
use nvt_drs::{InfoExibicao, NvApi, Session};
use serde::{Deserialize, Serialize};

use crate::arquivo;
use crate::congelado::{DrsCongelado, ExibicaoGravada};
use crate::jogo_teste::{self, EXES_DE_TESTE, JogoTeste, PERFIL_TESTE, base_jogo_de_teste};
use crate::preparo::{self, Preparo};
use crate::regras::{Regras, sha256};
use crate::retrato::{self, Retrato, ValorRegistro};

const ARQ_ESTADO: &str = "estado.json";
const ARQ_AMBIENTE: &str = "ambiente.json";
const ARQ_CATALOGO: &str = "settings.toml";
const ARQ_SNAPSHOT: &str = "snapshot-antes.json";
/// Arquivos do ambiente (apagados só quando tudo voltou).
const ARQUIVOS: [&str; 4] = [ARQ_ESTADO, ARQ_AMBIENTE, ARQ_CATALOGO, ARQ_SNAPSHOT];

/// Formato de `ambiente.json`.
const FORMATO: u32 = 1;

/// Gravações confirmadas e o que falhou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relato {
    pub confirmadas: usize,
    pub falhas: Vec<String>,
}

impl Relato {
    fn somar(&mut self, outro: Relato) {
        self.confirmadas += outro.confirmadas;
        self.falhas.extend(outro.falhas);
    }
}

impl From<Resultado> for Relato {
    fn from(r: Resultado) -> Self {
        Self {
            confirmadas: r.confirmadas,
            falhas: r.falhas,
        }
    }
}

/// Regras aplicadas (registro em `ambiente.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RegrasAplicadas {
    origem: String,
    sha_settings: String,
    sha_base: String,
    sha_catalogo: String,
    api: String,
}

/// `ambiente.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Registro {
    formato: u32,
    /// Exibição lida no início (fatos congelados), para um processo seguinte
    /// retomar com os mesmos fatos.
    #[serde(default)]
    exibicao: Option<ExibicaoGravada>,
    #[serde(default)]
    regras: Option<RegrasAplicadas>,
    #[serde(default)]
    preparo: Option<Preparo>,
}

/// Etapa do Desfazer, na ordem em que é desfeita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// O candidato ligado (`originais.json` do medidor).
    Candidato,
    /// As regras aplicadas (`motor::desfazer` + `sistema::desfazer`).
    Regras,
    /// O preparo do jogo de teste.
    Preparo,
}

/// Etapas do Desfazer, na ordem inversa da aplicação, pulando as ausentes.
pub fn etapas(candidato: bool, regras: bool, preparo: bool) -> Vec<Etapa> {
    [
        (candidato, Etapa::Candidato),
        (regras, Etapa::Regras),
        (preparo, Etapa::Preparo),
    ]
    .into_iter()
    .filter_map(|(tem, e)| tem.then_some(e))
    .collect()
}

/// O ambiente de uma execução.
pub struct Ambiente {
    pasta: PathBuf,
    exibicao: InfoExibicao,
    capacidades: Capabilities,
    gpu: String,
    driver: String,
    registro: Registro,
    retrato: Option<Retrato>,
}

fn texto(e: nvt_drs::Error) -> String {
    e.to_string()
}

fn abrir_api() -> Result<NvApi, String> {
    NvApi::load().map_err(|e| format!("driver NVIDIA: {e}"))
}

fn ler_estado(caminho: &Path) -> Result<Option<Estado>, String> {
    let e: Option<Estado> = arquivo::ler(caminho)?;
    match e {
        Some(e) if e.formato != motor::estado::FORMATO => {
            Err(format!("{ARQ_ESTADO}: formato {} desconhecido", e.formato))
        }
        outro => Ok(outro),
    }
}

impl Ambiente {
    /// Lê e congela as capacidades (GPU, driver, VRAM, refresh e VRR). Com um
    /// ambiente pendente na pasta (execução interrompida), retoma com os
    /// fatos e o snapshot de antes dele. Só lê.
    pub fn abrir(pasta: &Path) -> Result<Self, String> {
        let registro: Registro = arquivo::ler(&pasta.join(ARQ_AMBIENTE))?.unwrap_or(Registro {
            formato: FORMATO,
            ..Registro::default()
        });
        if registro.formato != FORMATO {
            return Err(format!(
                "{ARQ_AMBIENTE}: formato {} desconhecido",
                registro.formato
            ));
        }
        let retrato: Option<Retrato> = arquivo::ler(&pasta.join(ARQ_SNAPSHOT))?;
        let api = abrir_api()?;
        let d = DrsReal::abrir(&api).map_err(texto)?;
        let exibicao = registro.exibicao.map_or_else(|| d.exibicao(), Into::into);
        let d = DrsCongelado::com_exibicao(d, exibicao);
        let capacidades = varredura::capacidades(&d)?;
        let gpu = d
            .gpus()
            .map_err(texto)?
            .first()
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let driver = d.versao_driver().map_err(texto)?.to_string();
        Ok(Self {
            pasta: pasta.to_path_buf(),
            exibicao,
            capacidades,
            gpu,
            driver,
            registro,
            retrato,
        })
    }

    /// Capacidades congeladas, para o `meta.json.capacidades`.
    pub fn capacidades(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(&self.capacidades).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(m) = &mut v {
            m.insert("gpu".into(), self.gpu.clone().into());
            m.insert("driver".into(), self.driver.clone().into());
            m.insert("refresh_hz".into(), self.capacidades.refresh_hz().into());
        }
        v
    }

    fn caminho(&self, nome: &str) -> PathBuf {
        self.pasta.join(nome)
    }

    fn salvar_registro(&self) -> Result<(), String> {
        arquivo::gravar(&self.caminho(ARQ_AMBIENTE), &self.registro)
    }

    /// Antes da primeira gravação: snapshot do DRS e os fatos congelados no
    /// `ambiente.json`. Com snapshot já na pasta, fica o de antes.
    fn garantir_inicio(&mut self, s: &Session<'_>) -> Result<(), String> {
        if self.retrato.is_none() {
            let r = retrato::capturar(s)?;
            arquivo::gravar(&self.caminho(ARQ_SNAPSHOT), &r)?;
            self.retrato = Some(r);
        }
        if self.registro.exibicao.is_none() {
            self.registro.exibicao = Some(self.exibicao.into());
            self.salvar_registro()?;
        }
        Ok(())
    }

    /// Cópia do catálogo usado; recusa se o catálogo mudou desde a primeira
    /// aplicação (o Desfazer volta com a cópia).
    fn garantir_catalogo(&self, regras: &Regras) -> Result<(), String> {
        let c = self.caminho(ARQ_CATALOGO);
        match std::fs::read_to_string(&c) {
            Ok(t) if sha256(&t) == regras.sha_catalogo() => Ok(()),
            Ok(_) => Err(
                "regras/settings.toml mudou desde a primeira aplicação deste ambiente: rode o `voltar` antes"
                    .into(),
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                arquivo::gravar_bytes(&c, regras.catalogo_toml().as_bytes())
            }
            Err(e) => Err(format!("{ARQ_CATALOGO}: {e}")),
        }
    }

    /// Entradas do motor: o jogo de teste, se foi preparado.
    fn entradas(&self, api: &str) -> Result<Vec<JogoEntrada>, String> {
        jogo_teste::api_de(api)?;
        self.registro
            .preparo
            .iter()
            .map(|p| jogo_teste::entrada_do_jogo_de_teste(&p.exe, api))
            .collect()
    }

    /// Prepara o jogo de teste: copia o simulador com o nome do exe de teste
    /// e põe o exe no perfil de teste (criado se não existir). Um exe de teste
    /// por ambiente; de novo com o mesmo exe, não faz nada.
    pub fn preparar_jogo(&mut self, jogo: &JogoTeste) -> Result<(), String> {
        jogo_teste::validar_exe(&jogo.exe, &base_jogo_de_teste()?)?;
        // Retomada (execução interrompida) com o mesmo exe: refaz o que faltar.
        let registrado = match &self.registro.preparo {
            Some(p) if p.exe.eq_ignore_ascii_case(&jogo.exe) => Some(p.clone()),
            Some(p) => {
                return Err(format!(
                    "o jogo de teste já está preparado com {}: desfaça o ambiente antes",
                    p.exe
                ));
            }
            None => None,
        };
        if !jogo.origem.is_file() {
            return Err(format!(
                "simulador não encontrado: {}",
                jogo.origem.display()
            ));
        }
        if jogo
            .origem
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&jogo.exe))
        {
            return Err(format!(
                "o simulador já se chama {}: passe o exe original",
                jogo.exe
            ));
        }
        let api = abrir_api()?;
        let s = Session::open(&api).map_err(texto)?;
        self.garantir_inicio(&s)?;
        let p = match registrado {
            Some(p) => p,
            None => {
                let p = preparo::planejar(&s, jogo)?;
                // O registro vai antes de qualquer gravação.
                self.registro.preparo = Some(p.clone());
                self.salvar_registro()?;
                p
            }
        };
        std::fs::copy(&jogo.origem, &p.copia)
            .map_err(|e| format!("copiar o simulador para {}: {e}", p.copia.display()))?;
        preparo::executar(&s, &p)?;
        drop(s);
        // Confere relendo, numa sessão nova.
        let s = Session::open(&api).map_err(texto)?;
        if !preparo::exe_no_perfil(&s, &p.exe)? {
            return Err(format!(
                "{} não ficou no perfil “{PERFIL_TESTE}” depois de gravar",
                p.exe
            ));
        }
        Ok(())
    }

    /// Aplica as regras com o motor do `nv_tuner` (driver e Windows), com os
    /// fatos congelados e, se preparado, o jogo de teste na API do estrato.
    /// O original de cada ajuste vai para `estado.json` antes de gravar.
    /// Falhas de gravação vêm no [`Relato`]: com alguma, a base não é a das
    /// regras e o medidor deve abortar e desfazer.
    pub fn aplicar(&mut self, regras: &Regras, api: &str) -> Result<Relato, String> {
        let entradas = self.entradas(api)?;
        self.garantir_catalogo(regras)?;
        let nv = abrir_api()?;
        {
            let s = Session::open(&nv).map_err(texto)?;
            self.garantir_inicio(&s)?;
        }
        self.registro.regras = Some(RegrasAplicadas {
            origem: regras.origem.texto().to_owned(),
            sha_settings: regras.sha_settings.clone(),
            sha_base: regras.sha_base.clone(),
            sha_catalogo: regras.sha_catalogo(),
            api: api.to_owned(),
        });
        self.salvar_registro()?;

        let mut d = DrsCongelado::com_exibicao(DrsReal::abrir(&nv).map_err(texto)?, self.exibicao);
        let mut sis = SistemaReal::new(true);
        let caminho_estado = self.caminho(ARQ_ESTADO);
        let mut estado = ler_estado(&caminho_estado)?.unwrap_or_default();
        let mut retrato = self.retrato.clone().ok_or("snapshot de antes ausente")?;
        let sem_registro = Retrato {
            registro: Vec::new(),
            ..retrato.clone()
        };
        let caminho_snapshot = self.caminho(ARQ_SNAPSHOT);
        let r = aplicar_regras(
            &mut d,
            &mut sis,
            &mut estado,
            regras.conjunto(),
            &base_jogo_de_teste()?,
            &entradas,
            &mut retrato.registro,
            |reg| {
                let novo = Retrato {
                    registro: reg.to_vec(),
                    ..sem_registro.clone()
                };
                arquivo::gravar(&caminho_snapshot, &novo)
            },
            |e| e.salvar(&caminho_estado),
        );
        self.retrato = Some(retrato);
        r
    }

    /// Antes de cada sessão: replaneja com as mesmas regras, fatos congelados
    /// e estado; o driver e o Windows têm de estar exatamente como a base
    /// (nada a gravar nem a voltar). Chame com o candidato desligado. Só lê.
    pub fn conferir(&self, regras: &Regras, api: &str) -> Result<(), String> {
        let entradas = self.entradas(api)?;
        let aplicadas = self
            .registro
            .regras
            .as_ref()
            .ok_or("nenhuma regra aplicada neste ambiente")?;
        if aplicadas.sha_base != regras.sha_base || aplicadas.sha_catalogo != regras.sha_catalogo()
        {
            return Err(format!(
                "as regras aplicadas são outras ({} base {}); aplique {} antes",
                aplicadas.origem,
                curto(&aplicadas.sha_base),
                regras.origem
            ));
        }
        let estado = ler_estado(&self.caminho(ARQ_ESTADO))?.unwrap_or_default();
        let nv = abrir_api()?;
        let d = DrsCongelado::com_exibicao(DrsReal::abrir(&nv).map_err(texto)?, self.exibicao);
        let v = diferencas_da_base(
            &d,
            &SistemaReal::new(true),
            &estado,
            regras.conjunto(),
            &base_jogo_de_teste()?,
            &entradas,
        )?;
        if v.is_empty() {
            Ok(())
        } else {
            Err(format!("a base mudou fora do medidor: {}", v.join("; ")))
        }
    }

    /// O plano das regras com os fatos congelados: globais, perfil de teste
    /// (o que receberia, mesmo sem preparo) e Windows, com o que ainda falta
    /// gravar. Só lê.
    pub fn plano(&self, regras: &Regras, api: &str) -> Result<String, String> {
        let entradas = self.entradas(api)?;
        let exe = self
            .registro
            .preparo
            .as_ref()
            .map_or(EXES_DE_TESTE[1], |p| p.exe.as_str());
        let fatos = jogo_teste::fatos(exe, api)?;
        let estado = ler_estado(&self.caminho(ARQ_ESTADO))?.unwrap_or_default();
        let conjunto = regras.conjunto();
        let plano = nucleo::avaliar(
            &self.capacidades,
            std::slice::from_ref(&fatos),
            &estado.preferencias,
            conjunto,
        );
        let jogo = motor::Jogo {
            nome: PERFIL_TESTE.into(),
            exe: exe.into(),
            perfil: PERFIL_TESTE.into(),
            criar: false,
            fatos,
        };
        let windows = sistema::desejados(&plano, &conjunto.catalogo, std::slice::from_ref(&jogo));

        let nv = abrir_api()?;
        let d = DrsCongelado::com_exibicao(DrsReal::abrir(&nv).map_err(texto)?, self.exibicao);
        let base = base_jogo_de_teste()?;
        let diff = motor::planejar(&d, conjunto, &base, &estado, &entradas)?;
        let sis = SistemaReal::new(true);
        let (ajustes, reverter) = sistema::planejar(
            &sis,
            &diff.plano,
            &conjunto.catalogo,
            &diff.jogos,
            &estado,
            diff.capacidades.hags,
        )?;

        let c = &self.capacidades;
        let mut t = format!(
            "regras: {} (settings {}, base {})\n",
            regras.origem,
            curto(&regras.sha_settings),
            curto(&regras.sha_base)
        );
        t.push_str(&format!(
            "capacidades (congeladas): {} · {} · driver {} · VRAM {} MB · {} · VRR possível {} · ativo {}\n",
            self.gpu,
            c.arquitetura,
            self.driver,
            c.vram_mb,
            c.refresh_hz()
                .map_or_else(|| "refresh ?".into(), |h| format!("{h} Hz")),
            opcao(c.vrr.possivel),
            opcao(c.vrr.ativo),
        ));
        let pendente_drs = |alvo: &Alvo, setting: &str| {
            diff.mudancas
                .iter()
                .find(|m| &m.alvo == alvo && m.mudanca.setting == setting)
                .map(|m| m.mudanca.valor_anterior)
        };
        let linha = |m: &nucleo::SettingChange, pend: Option<Option<u32>>| {
            let valor = m.valor_nome.clone().unwrap_or_else(|| m.valor.to_string());
            let regra = m.origem.regra().unwrap_or("preferência");
            let estado = match pend {
                None => "ok".to_owned(),
                Some(None) => "a gravar (hoje não definida)".to_owned(),
                Some(Some(v)) => format!("a gravar (hoje {v})"),
            };
            format!("  - {} = {valor} [{regra}] {estado}\n", m.setting)
        };
        t.push_str(&format!("global ({}):\n", plano.global.len()));
        for m in &plano.global {
            t.push_str(&linha(m, pendente_drs(&Alvo::Global, &m.setting)));
        }
        let alvo_teste = Alvo::Jogo(PERFIL_TESTE.into());
        let do_teste = plano.mudancas(&alvo_teste);
        let preparado = self.registro.preparo.is_some();
        t.push_str(&format!(
            "perfil “{PERFIL_TESTE}” ({exe}, {api}{}) ({}):\n",
            if preparado {
                ""
            } else {
                "; não preparado: o que receberia"
            },
            do_teste.len()
        ));
        for m in do_teste {
            let pend = if preparado {
                pendente_drs(&alvo_teste, &m.setting)
            } else {
                Some(None)
            };
            t.push_str(&linha(m, pend));
        }
        t.push_str(&format!("Windows ({}):\n", windows.len()));
        for (setting, local, valor) in &windows {
            let pend = ajustes.iter().find(|a| a.local.mesmo(local));
            let estado = match pend {
                None if local.chave.contains(&jogo.exe) && !preparado => "a gravar".to_owned(),
                None => "ok".to_owned(),
                Some(a) => format!("a gravar (hoje {:?})", a.de),
            };
            t.push_str(&format!(
                "  - {} = {valor} [{setting}] {estado}\n",
                local.descricao()
            ));
        }
        for o in &diff.reverter {
            t.push_str(&format!(
                "  - volta ao original: 0x{:08X} em {:?}\n",
                o.id, o.perfil
            ));
        }
        for o in &reverter {
            t.push_str(&format!("  - volta ao original: {}\n", o.local.descricao()));
        }
        for i in &diff.ignorados {
            t.push_str(&format!("  ! {i}\n"));
        }
        let n = diff.mudancas.len() + diff.reverter.len() + ajustes.len() + reverter.len();
        t.push_str(&if n == 0 {
            "o driver e o Windows já estão como as regras\n".to_owned()
        } else {
            format!("{n} ajuste(s) a gravar ou voltar\n")
        });
        Ok(t)
    }

    /// Desfaz regras e preparo (o candidato é do medidor: ver
    /// [`Ambiente::desfazer_com`]), compara com o snapshot de antes e só então
    /// apaga os arquivos do ambiente. Algo que não voltou = erro com a lista,
    /// e os arquivos ficam para a próxima tentativa.
    pub fn desfazer(&mut self) -> Result<Relato, String> {
        self.desfazer_com(false, || Ok(()))
    }

    /// Como [`Ambiente::desfazer`], voltando antes o candidato ligado
    /// (`candidato_ligado`), na ordem candidato → regras → preparo. Uma etapa
    /// que falha para tudo: as seguintes continuam aplicadas e registradas.
    pub fn desfazer_com(
        &mut self,
        candidato_ligado: bool,
        voltar_candidato: impl FnOnce() -> Result<(), String>,
    ) -> Result<Relato, String> {
        let regras = self.registro.regras.is_some() || self.caminho(ARQ_ESTADO).exists();
        let preparo = self.registro.preparo.is_some();
        let comparar = self.retrato.is_some();
        let mut passos = PassosReais {
            amb: self,
            candidato: Some(voltar_candidato),
        };
        desfazer_em_ordem(
            &mut passos,
            etapas(candidato_ligado, regras, preparo),
            comparar,
        )
    }

    /// Etapa "regras": `motor::desfazer` e `sistema::desfazer` com o catálogo
    /// copiado.
    fn desfazer_regras(&mut self) -> Result<Relato, String> {
        let caminho_estado = self.caminho(ARQ_ESTADO);
        let mut r = Relato::default();
        if let Some(mut estado) = ler_estado(&caminho_estado)? {
            let texto_cat = std::fs::read_to_string(self.caminho(ARQ_CATALOGO))
                .map_err(|e| format!("catálogo copiado ({ARQ_CATALOGO}): {e}"))?;
            let catalogo = Catalogo::from_toml("settings.toml", &texto_cat)
                .map_err(|e| format!("catálogo copiado: {e}"))?;
            let nv = abrir_api()?;
            let mut d = DrsReal::abrir(&nv).map_err(texto)?;
            r = voltar_regras(
                &mut d,
                &mut SistemaReal::new(true),
                &catalogo,
                &mut estado,
                |e| e.salvar(&caminho_estado),
            )?;
            if !estado.originais.is_empty() || !estado.sistema.is_empty() {
                r.falhas.push(format!(
                    "{} ajuste(s) do driver e {} do Windows ainda registrados",
                    estado.originais.len(),
                    estado.sistema.len()
                ));
            }
        }
        if r.falhas.is_empty() {
            self.registro.regras = None;
            self.salvar_registro()?;
        }
        Ok(r)
    }

    /// Etapa "preparo": tira do DRS só o que o kit pôs e apaga a cópia.
    fn desfazer_preparo(&mut self) -> Result<Relato, String> {
        let Some(p) = self.registro.preparo.clone() else {
            return Ok(Relato::default());
        };
        let mut r = Relato::default();
        let nv = abrir_api()?;
        {
            let s = Session::open(&nv).map_err(texto)?;
            r.confirmadas += preparo::desfazer_no_drs(&s, &p)?;
        }
        match std::fs::remove_file(&p.copia) {
            Ok(()) => r.confirmadas += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => r.falhas.push(format!("apagar {}: {e}", p.copia.display())),
        }
        let s = Session::open(&nv).map_err(texto)?;
        r.falhas.extend(preparo::sobras(&s, &p)?);
        r.falhas.dedup();
        if r.falhas.is_empty() {
            self.registro.preparo = None;
            self.salvar_registro()?;
        }
        Ok(r)
    }

    /// Compara o DRS e o registro de agora com o snapshot de antes.
    fn comparar_com_antes(&self) -> Result<(), String> {
        let Some(antes) = &self.retrato else {
            return Ok(());
        };
        let nv = abrir_api()?;
        let s = Session::open(&nv).map_err(texto)?;
        let agora = retrato::capturar(&s)?;
        let mut v = retrato::diferencas(antes, &agora);
        v.extend(retrato::diferencas_registro(
            &SistemaReal::new(true),
            &antes.registro,
        ));
        if v.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "o DRS ou o registro não voltaram ao de antes: {}",
                v.join("; ")
            ))
        }
    }

    fn apagar_arquivos(&mut self) -> Result<(), String> {
        for nome in ARQUIVOS {
            arquivo::apagar(&self.caminho(nome))?;
        }
        // Só se ficou vazia.
        let _ = std::fs::remove_dir(&self.pasta);
        self.registro = Registro {
            formato: FORMATO,
            ..Registro::default()
        };
        self.retrato = None;
        Ok(())
    }
}

fn curto(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn opcao(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "sim",
        Some(false) => "não",
        None => "?",
    }
}

/// Passos do Desfazer (o real e o dos testes).
trait Passos {
    fn candidato(&mut self) -> Result<(), String>;
    fn regras(&mut self) -> Result<Relato, String>;
    fn preparo(&mut self) -> Result<Relato, String>;
    fn comparar(&mut self) -> Result<(), String>;
    fn apagar_arquivos(&mut self) -> Result<(), String>;
}

struct PassosReais<'a, F> {
    amb: &'a mut Ambiente,
    candidato: Option<F>,
}

impl<F: FnOnce() -> Result<(), String>> Passos for PassosReais<'_, F> {
    fn candidato(&mut self) -> Result<(), String> {
        self.candidato.take().map_or(Ok(()), |f| f())
    }

    fn regras(&mut self) -> Result<Relato, String> {
        self.amb.desfazer_regras()
    }

    fn preparo(&mut self) -> Result<Relato, String> {
        self.amb.desfazer_preparo()
    }

    fn comparar(&mut self) -> Result<(), String> {
        self.amb.comparar_com_antes()
    }

    fn apagar_arquivos(&mut self) -> Result<(), String> {
        self.amb.apagar_arquivos()
    }
}

/// Roda as etapas na ordem; a primeira que não volta por inteiro para tudo.
/// Os arquivos do ambiente só somem com todas confirmadas e o snapshot igual.
fn desfazer_em_ordem(
    p: &mut impl Passos,
    lista: Vec<Etapa>,
    comparar: bool,
) -> Result<Relato, String> {
    let mut r = Relato::default();
    let parar = |etapa: &str, falhas: &[String]| {
        format!(
            "{etapa} não voltou por inteiro ({}); o resto continua aplicado e registrado: rode o `voltar` de novo",
            falhas.join("; ")
        )
    };
    for e in lista {
        match e {
            Etapa::Candidato => {
                p.candidato().map_err(|x| parar("o candidato", &[x]))?;
                r.confirmadas += 1;
            }
            Etapa::Regras => {
                let x = p.regras().map_err(|x| parar("as regras", &[x]))?;
                if !x.falhas.is_empty() {
                    return Err(parar("as regras", &x.falhas));
                }
                r.somar(x);
            }
            Etapa::Preparo => {
                let x = p.preparo().map_err(|x| parar("o preparo", &[x]))?;
                if !x.falhas.is_empty() {
                    return Err(parar("o preparo", &x.falhas));
                }
                r.somar(x);
            }
        }
    }
    if comparar {
        p.comparar()?;
    }
    p.apagar_arquivos()?;
    Ok(r)
}

/// Aplica as regras pelo motor: driver (com os fatos de `d`) e Windows. O
/// valor de antes de cada lugar novo do registro vai para `registro_antes`
/// (persistido) antes de gravar; os originais vão para o estado pelo motor.
#[allow(clippy::too_many_arguments)]
fn aplicar_regras<D: DriverStore, S: Sistema>(
    d: &mut D,
    s: &mut S,
    estado: &mut Estado,
    conjunto: &ConjuntoRegras,
    base: &BaseJogos,
    entradas: &[JogoEntrada],
    registro_antes: &mut Vec<ValorRegistro>,
    mut persistir_registro: impl FnMut(&[ValorRegistro]) -> Result<(), String>,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Relato, String> {
    estado.ligado = true;
    let diff = motor::planejar(&*d, conjunto, base, estado, entradas)?;
    if !diff.ignorados.is_empty() {
        return Err(format!(
            "o motor deixou o jogo de teste de fora: {}",
            diff.ignorados.join("; ")
        ));
    }
    for j in &diff.jogos {
        if j.criar || !j.perfil.eq_ignore_ascii_case(PERFIL_TESTE) {
            return Err(format!(
                "{} não está no perfil “{PERFIL_TESTE}”: prepare o jogo de teste antes",
                j.exe
            ));
        }
    }
    let (ajustes, reverter) = sistema::planejar(
        &*s,
        &diff.plano,
        &conjunto.catalogo,
        &diff.jogos,
        estado,
        diff.capacidades.hags,
    )?;
    let mut novos = false;
    for a in &ajustes {
        if !registro_antes.iter().any(|v| v.local.mesmo(&a.local)) {
            registro_antes.push(ValorRegistro {
                local: a.local.clone(),
                anterior: retrato::ler_anterior(&*s, &a.local)?,
            });
            novos = true;
        }
    }
    if novos {
        persistir_registro(registro_antes)?;
    }
    let mut r = Relato::default();
    if !diff.vazio() {
        r.somar(motor::aplicar(d, &conjunto.catalogo, estado, &diff, &mut persistir)?.into());
    }
    if !ajustes.is_empty() || !reverter.is_empty() {
        r.somar(sistema::aplicar(s, estado, &ajustes, &reverter, &mut persistir)?.into());
    }
    Ok(r)
}

/// Volta as regras: `motor::desfazer` e `sistema::desfazer`.
fn voltar_regras<D: DriverStore, S: Sistema>(
    d: &mut D,
    s: &mut S,
    catalogo: &Catalogo,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Relato, String> {
    let mut r: Relato = motor::desfazer(d, catalogo, estado, &mut persistir)?.into();
    r.somar(sistema::desfazer(s, estado, &mut persistir)?.into());
    Ok(r)
}

/// O que difere da base: o que o motor gravaria ou voltaria agora.
fn diferencas_da_base<D: DriverStore, S: Sistema>(
    d: &D,
    s: &S,
    estado: &Estado,
    conjunto: &ConjuntoRegras,
    base: &BaseJogos,
    entradas: &[JogoEntrada],
) -> Result<Vec<String>, String> {
    let diff = motor::planejar(d, conjunto, base, estado, entradas)?;
    let (ajustes, reverter) = sistema::planejar(
        s,
        &diff.plano,
        &conjunto.catalogo,
        &diff.jogos,
        estado,
        diff.capacidades.hags,
    )?;
    let perfil = |a: &Alvo| match a {
        Alvo::Global => "global".to_owned(),
        Alvo::Jogo(n) => format!("“{n}”"),
    };
    let mut v: Vec<String> = diff
        .mudancas
        .iter()
        .map(|m| {
            format!(
                "{} em {}: {:?} em vez de {}",
                m.mudanca.setting,
                perfil(&m.alvo),
                m.mudanca.valor_anterior,
                m.mudanca.valor
            )
        })
        .collect();
    v.extend(diff.reverter.iter().map(|o| {
        format!(
            "0x{:08X} em {:?} deveria ter voltado ao original",
            o.id, o.perfil
        )
    }));
    v.extend(diff.ignorados.iter().cloned());
    v.extend(
        diff.jogos
            .iter()
            .filter(|j| j.criar)
            .map(|j| format!("{} sem o perfil de teste", j.exe)),
    );
    v.extend(
        ajustes
            .iter()
            .map(|a| format!("{} em vez de {:?}", a.descricao(), a.de)),
    );
    v.extend(
        reverter
            .iter()
            .map(|o| format!("{} deveria ter voltado ao original", o.local.descricao())),
    );
    Ok(v)
}

/// O que está pendente na pasta do ambiente (execução interrompida ou não
/// desfeita); `None` = nada.
pub fn pendente(pasta: &Path) -> Result<Option<String>, String> {
    let registro: Option<Registro> = arquivo::ler(&pasta.join(ARQ_AMBIENTE))?;
    let estado = ler_estado(&pasta.join(ARQ_ESTADO))?;
    let mut partes = Vec::new();
    if let Some(r) = registro.as_ref().and_then(|r| r.regras.as_ref()) {
        partes.push(format!(
            "regras de {} aplicadas (settings {}, base {}, API {})",
            r.origem,
            curto(&r.sha_settings),
            curto(&r.sha_base),
            r.api
        ));
    }
    if let Some(e) = &estado {
        if !e.originais.is_empty() || !e.sistema.is_empty() {
            partes.push(format!(
                "{} ajuste(s) do driver e {} do Windows a voltar",
                e.originais.len(),
                e.sistema.len()
            ));
        }
    }
    if let Some(p) = registro.as_ref().and_then(|r| r.preparo.as_ref()) {
        partes.push(format!(
            "jogo de teste preparado ({}; perfil {}; {} exe(s) adicionado(s))",
            p.exe,
            if p.perfil_criado {
                "criado pelo kit"
            } else {
                "que já existia"
            },
            p.apps_adicionados.len()
        ));
    }
    if partes.is_empty() && pasta.join(ARQ_SNAPSHOT).exists() {
        partes.push("comparação com o DRS de antes pendente".into());
    }
    if partes.is_empty() && ARQUIVOS.iter().any(|n| pasta.join(n).exists()) {
        partes.push(format!("arquivos do ambiente em {}", pasta.display()));
    }
    Ok((!partes.is_empty()).then(|| partes.join("; ")))
}

#[cfg(test)]
mod testes {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use nv_tuner::nucleo::catalogo::Raiz;
    use nv_tuner::nucleo::{Arquitetura, Escopo, Preferences};
    use nvt_drs::{ProfileRef, SettingValue};

    use super::*;
    use crate::congelado::falso::DrsFalso;
    use crate::regras::{Origem, carregar_regras};

    /// Energia (Power management mode) e desempenho máximo.
    const ENERGIA: u32 = 0x1057_EB71;

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "nvt-ambiente-{nome}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn por_jogo_so_no_perfil_de_teste() {
        let regras = carregar_regras(&Origem::Arvore).unwrap_or_else(|e| panic!("{e}"));
        let mut caps = Capabilities::tipicas(Arquitetura::Turing);
        caps.refresh_mhz = Some(240_000);
        let fatos = jogo_teste::fatos(EXES_DE_TESTE[1], "dx12").unwrap();
        let plano = nucleo::avaliar(
            &caps,
            std::slice::from_ref(&fatos),
            &Preferences::default(),
            regras.conjunto(),
        );
        let alvo = Alvo::Jogo(PERFIL_TESTE.into());
        let por_jogo: Vec<&nucleo::Rule> = regras
            .conjunto()
            .regras
            .iter()
            .filter(|r| r.escopo == Escopo::PorJogo)
            .collect();
        assert!(!por_jogo.is_empty());
        // Nenhuma mudança de regra por jogo no global; só o perfil de teste
        // como alvo por jogo.
        let regra_de = |m: &nucleo::SettingChange| m.origem.regra().map(str::to_owned);
        for m in &plano.global {
            let id = regra_de(m);
            assert!(
                !por_jogo.iter().any(|r| Some(&r.id) == id.as_ref()),
                "regra por jogo no global: {id:?}"
            );
        }
        assert!(plano.por_jogo.keys().all(|k| k == PERFIL_TESTE));
        // Toda regra por jogo que casa sai no alvo do jogo de teste.
        let no_teste: Vec<String> = plano.mudancas(&alvo).iter().filter_map(regra_de).collect();
        for r in &por_jogo {
            let casa = r.quando.casa(&caps, Some(&fatos), &Preferences::default());
            if casa {
                assert!(no_teste.contains(&r.id), "{} casa e não saiu", r.id);
            }
            // Regras de DLSS não casam (sem DLSS no simulador).
            if r.quando.jogo_dlss.is_some() || r.quando.jogo_dlss_min.is_some() {
                assert!(!casa && !no_teste.contains(&r.id), "{}", r.id);
            }
        }
        // A energia em desempenho máximo vem pela base, no perfil de teste.
        let energia = plano
            .mudanca(&alvo, "energia")
            .expect("energia no perfil de teste");
        assert_eq!(energia.id, ENERGIA);
        assert_eq!(energia.valor_nome.as_deref(), Some("desempenho_maximo"));
        assert!(plano.global.iter().all(|m| m.id != ENERGIA));
    }

    /// Passos que só registram a ordem.
    #[derive(Default)]
    struct Registrador {
        feitos: Vec<&'static str>,
        falha_em: Option<&'static str>,
        falhas_em: Option<&'static str>,
    }

    impl Registrador {
        fn passo(&mut self, nome: &'static str) -> Result<Relato, String> {
            self.feitos.push(nome);
            if self.falha_em == Some(nome) {
                return Err(format!("{nome} falhou"));
            }
            let falhas = if self.falhas_em == Some(nome) {
                vec![format!("{nome}: 1 não voltou")]
            } else {
                vec![]
            };
            Ok(Relato {
                confirmadas: 1,
                falhas,
            })
        }
    }

    impl Passos for Registrador {
        fn candidato(&mut self) -> Result<(), String> {
            self.passo("candidato").map(|_| ())
        }
        fn regras(&mut self) -> Result<Relato, String> {
            self.passo("regras")
        }
        fn preparo(&mut self) -> Result<Relato, String> {
            self.passo("preparo")
        }
        fn comparar(&mut self) -> Result<(), String> {
            self.passo("comparar").map(|_| ())
        }
        fn apagar_arquivos(&mut self) -> Result<(), String> {
            self.passo("apagar").map(|_| ())
        }
    }

    #[test]
    fn ordem() {
        use Etapa::*;
        assert_eq!(etapas(true, true, true), [Candidato, Regras, Preparo]);
        assert_eq!(etapas(false, true, true), [Regras, Preparo]);
        assert_eq!(etapas(true, false, true), [Candidato, Preparo]);
        assert_eq!(etapas(false, false, false), []);

        // Tudo volta: candidato → regras → preparo → snapshot → arquivos.
        let mut p = Registrador::default();
        let r = desfazer_em_ordem(&mut p, etapas(true, true, true), true).unwrap();
        assert_eq!(
            p.feitos,
            ["candidato", "regras", "preparo", "comparar", "apagar"]
        );
        assert_eq!(r.confirmadas, 3);

        // Etapas ausentes são puladas.
        let mut p = Registrador::default();
        desfazer_em_ordem(&mut p, etapas(false, true, false), true).unwrap();
        assert_eq!(p.feitos, ["regras", "comparar", "apagar"]);

        // Candidato que não volta: regras e preparo ficam; arquivos também.
        let mut p = Registrador {
            falha_em: Some("candidato"),
            ..Registrador::default()
        };
        let e = desfazer_em_ordem(&mut p, etapas(true, true, true), true).unwrap_err();
        assert_eq!(p.feitos, ["candidato"]);
        assert!(e.contains("candidato"), "{e}");

        // Regras com falha: o preparo não é desfeito e os arquivos ficam.
        let mut p = Registrador {
            falhas_em: Some("regras"),
            ..Registrador::default()
        };
        assert!(desfazer_em_ordem(&mut p, etapas(true, true, true), true).is_err());
        assert_eq!(p.feitos, ["candidato", "regras"]);

        // Snapshot diferente: os arquivos ficam.
        let mut p = Registrador {
            falha_em: Some("comparar"),
            ..Registrador::default()
        };
        assert!(desfazer_em_ordem(&mut p, etapas(false, true, true), true).is_err());
        assert_eq!(p.feitos, ["regras", "preparo", "comparar"]);
    }

    /// Registro do Windows em memória.
    #[derive(Default)]
    struct SistemaFalso {
        dwords: RefCell<BTreeMap<(String, String), u32>>,
    }

    fn chave(c: &str, v: &str) -> (String, String) {
        (c.to_lowercase(), v.to_lowercase())
    }

    impl Sistema for SistemaFalso {
        fn ler_dword(&self, _: Raiz, c: &str, v: &str) -> Result<Option<u32>, String> {
            Ok(self.dwords.borrow().get(&chave(c, v)).copied())
        }
        fn ler_texto(&self, _: Raiz, _: &str, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn gravar_dword(&mut self, _: Raiz, c: &str, v: &str, d: u32) -> Result<(), String> {
            self.dwords.borrow_mut().insert(chave(c, v), d);
            Ok(())
        }
        fn gravar_texto(&mut self, _: Raiz, _: &str, _: &str, _: &str) -> Result<(), String> {
            Err("sem REG_SZ no falso".into())
        }
        fn apagar_valor(&mut self, _: Raiz, c: &str, v: &str) -> Result<(), String> {
            self.dwords.borrow_mut().remove(&chave(c, v));
            Ok(())
        }
        fn chave_existe(&self, _: Raiz, c: &str) -> bool {
            let c = c.to_lowercase();
            self.dwords.borrow().keys().any(|(k, _)| k == &c)
        }
        fn apagar_chave_vazia(&mut self, _: Raiz, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn hkcu_do_usuario(&self) -> bool {
            true
        }
    }

    /// Regras da árvore mais um ajuste do Windows por jogo (IFEO) e uma
    /// setting global, para exercitar o registro e o estado.
    fn regras_com_windows() -> Regras {
        let raiz = crate::raiz_repositorio();
        let s = std::fs::read_to_string(raiz.join("regras/settings.toml")).unwrap();
        let mut b = std::fs::read_to_string(raiz.join("regras/base.toml")).unwrap();
        b.push_str(
            r#"
[[regra]]
id = "teste-prioridade-alta"
descricao = "teste"
status = "estavel"
escopo = "por_jogo"
impacto_visual = "nenhum"
prioridade = 50
motivo = "teste"
evidencia = "teste"

[regra.quando]
jogo_competitivo = true

[regra.aplicar]
prioridade_cpu = "alta"
"#,
        );
        regras_de_texto(&s, &b)
    }

    fn regras_de_texto(s: &str, b: &str) -> Regras {
        crate::regras::regras_de_texto(s, b).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn regras_ida_e_volta_com_fakes() {
        let regras = regras_com_windows();
        let base = base_jogo_de_teste().unwrap();
        let exe = EXES_DE_TESTE[1];
        let entradas = vec![jogo_teste::entrada_do_jogo_de_teste(exe, "vulkan").unwrap()];
        let mut drs = DrsFalso::com_perfil(PERFIL_TESTE, &[exe]);
        drs.refresh.set(240_000);
        // Um valor do usuário no global, que tem de voltar.
        drs.base.insert(0x0019_8FFF, SettingValue::Dword(0));
        let antes = drs.clone();
        let mut d = DrsCongelado::congelar(drs);
        let mut s = SistemaFalso::default();
        let mut estado = Estado::default();
        let mut registro = Vec::new();
        let mut gravacoes_estado = 0;
        let mut gravacoes_registro = 0;

        let r = aplicar_regras(
            &mut d,
            &mut s,
            &mut estado,
            regras.conjunto(),
            &base,
            &entradas,
            &mut registro,
            |_| {
                gravacoes_registro += 1;
                Ok(())
            },
            |_| {
                gravacoes_estado += 1;
                Ok(())
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(r.falhas.is_empty(), "{:?}", r.falhas);
        assert!(r.confirmadas > 0);
        assert!(gravacoes_estado >= 2 && gravacoes_registro == 1);
        // Energia só no perfil de teste; IFEO do exe de teste em "alta" (3). Do
        // Windows, só isso: com o HAGS desligado no PC, o kit não o liga.
        let teste = ProfileRef::Named(PERFIL_TESTE.into());
        assert_eq!(d.interno().valor(&teste, ENERGIA), Some(1));
        assert_eq!(d.interno().valor(&ProfileRef::Base, ENERGIA), None);
        assert_eq!(registro.len(), 1);
        assert!(registro[0].local.chave.contains(exe));
        assert_eq!(
            registro[0].anterior,
            nv_tuner::motor::sistema::Anterior::Dword(None)
        );
        assert!(!estado.originais.is_empty() && estado.sistema.len() == 1);

        // Base conferida: nada a gravar.
        let v = diferencas_da_base(&d, &s, &estado, regras.conjunto(), &base, &entradas).unwrap();
        assert!(v.is_empty(), "{v:?}");
        // Alguém mexe no driver fora do medidor: a conferência acha.
        d.gravar_setting(&teste, ENERGIA, &SettingValue::Dword(5))
            .unwrap();
        let v = diferencas_da_base(&d, &s, &estado, regras.conjunto(), &base, &entradas).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].contains("energia"), "{v:?}");
        d.gravar_setting(&teste, ENERGIA, &SettingValue::Dword(1))
            .unwrap();

        // Volta: driver e registro como antes, estado vazio.
        let r = voltar_regras(
            &mut d,
            &mut s,
            &regras.conjunto().catalogo,
            &mut estado,
            |_| Ok(()),
        )
        .unwrap();
        assert!(r.falhas.is_empty(), "{:?}", r.falhas);
        assert!(estado.originais.is_empty() && estado.sistema.is_empty());
        assert!(!estado.ligado);
        assert_eq!(d.interno().base, antes.base);
        assert_eq!(d.interno().perfis[0].settings, antes.perfis[0].settings);
        assert!(retrato::diferencas_registro(&s, &registro).is_empty());
    }

    #[test]
    fn sem_preparo_o_motor_nao_cria_perfil() {
        let regras = carregar_regras(&Origem::Arvore).unwrap();
        let base = base_jogo_de_teste().unwrap();
        let entradas =
            vec![jogo_teste::entrada_do_jogo_de_teste(EXES_DE_TESTE[0], "dx11").unwrap()];
        // O exe de teste não está em perfil nenhum.
        let mut d = DrsCongelado::congelar(DrsFalso::default());
        let mut s = SistemaFalso::default();
        let mut estado = Estado::default();
        let e = aplicar_regras(
            &mut d,
            &mut s,
            &mut estado,
            regras.conjunto(),
            &base,
            &entradas,
            &mut Vec::new(),
            |_| Ok(()),
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(e.contains("prepare o jogo de teste"), "{e}");
        assert!(d.interno().perfis.is_empty());
        assert!(estado.originais.is_empty());
    }

    #[test]
    fn pendente_le_a_pasta() {
        let p = pasta("pendente");
        assert_eq!(pendente(&p).unwrap(), None);
        let reg = Registro {
            formato: FORMATO,
            exibicao: None,
            regras: Some(RegrasAplicadas {
                origem: "arvore".into(),
                sha_settings: "a".repeat(64),
                sha_base: "b".repeat(64),
                sha_catalogo: "a".repeat(64),
                api: "dx12".into(),
            }),
            preparo: Some(Preparo {
                exe: EXES_DE_TESTE[1].into(),
                copia: p.join(EXES_DE_TESTE[1]),
                perfil_criado: true,
                apps_antes: vec![],
                apps_adicionados: vec![EXES_DE_TESTE[1].into()],
            }),
        };
        arquivo::gravar(&p.join(ARQ_AMBIENTE), &reg).unwrap();
        let t = pendente(&p).unwrap().unwrap();
        assert!(t.contains("regras de arvore"), "{t}");
        assert!(t.contains("nvt-bevy-jogo.exe"), "{t}");
        assert!(t.contains("criado pelo kit"), "{t}");
        // Ida e volta do registro.
        let volta: Registro = arquivo::ler(&p.join(ARQ_AMBIENTE)).unwrap().unwrap();
        assert_eq!(volta, reg);
        // Só o catálogo copiado: ainda há arquivos do ambiente.
        std::fs::remove_file(p.join(ARQ_AMBIENTE)).unwrap();
        std::fs::write(p.join(ARQ_CATALOGO), "x").unwrap();
        assert!(pendente(&p).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    #[ignore = "grava no DRS e no registro"]
    fn aplicar_e_desfazer() {
        // H4 automatizado: aplica as regras da árvore (livre + jogo de teste)
        // e desfaz; o Desfazer compara com o snapshot de antes.
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../local/medicao/ambiente-teste");
        assert_eq!(pendente(&p).unwrap(), None, "ambiente de teste pendente");
        let regras = carregar_regras(&Origem::Arvore).unwrap();
        let mut amb = Ambiente::abrir(&p).unwrap();
        let sim = std::env::current_exe().unwrap();
        let jogo = JogoTeste {
            exe: EXES_DE_TESTE[1].into(),
            origem: sim,
        };
        let feito = (|| -> Result<(), String> {
            amb.preparar_jogo(&jogo)?;
            let r = amb.aplicar(&regras, "dx12")?;
            assert!(r.falhas.is_empty(), "{:?}", r.falhas);
            amb.conferir(&regras, "dx12")?;
            println!("{}", amb.plano(&regras, "dx12")?);
            Ok(())
        })();
        let desfeito = amb.desfazer();
        feito.unwrap();
        desfeito.unwrap();
        assert_eq!(pendente(&p).unwrap(), None);
    }
}

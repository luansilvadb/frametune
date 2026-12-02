//! Jogos instalados e jogos abertos, a partir da detecção.
//!
//! A pasta de um jogo aberto nunca é lida (anticheat): a análise usa
//! [`analisar_com_lista_de_processos`], que relê a lista de processos antes de
//! abrir cada arquivo.

use nvt_drs::InfoExibicao;

use crate::deteccao::facts::analisar_com_lista_de_processos;
use crate::deteccao::{
    ANTICHEAT_SO_DURANTE_JOGO, AnaliseJogo, ApiGrafica, Confianca, DetectedGame, GameTraits,
    ProcessosDoSistema, ServicosSistema, em_execucao, listar_processos, varrer_bibliotecas,
};
use crate::nucleo::{
    Api, Arquitetura, BaseJogos, Capabilities, EstadoVrr, GameFacts, JogoCurado, Versao,
};

use super::driver::DriverStore;

/// Jogo detectado, pronto para ser cruzado com o driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JogoEntrada {
    /// Nome no launcher (vira nome do perfil se o app precisar criá-lo).
    pub nome: String,
    /// Nome do arquivo do exe principal (ex.: `cs2.exe`).
    pub exe: String,
    pub api: Api,
    /// Versão do `nvngx_dlss.dll`; `None` = sem DLSS.
    pub dlss: Option<Versao>,
    pub reflex: Option<bool>,
    pub anticheat_kernel: Option<bool>,
    pub steam_appid: Option<u32>,
}

impl JogoEntrada {
    /// Jogo mínimo (testes): API desconhecida, resto desconhecido.
    pub fn new(nome: impl Into<String>, exe: impl Into<String>) -> Self {
        Self {
            nome: nome.into(),
            exe: exe.into(),
            api: Api::Desconhecida,
            dlss: None,
            reflex: None,
            anticheat_kernel: None,
            steam_appid: None,
        }
    }

    /// Fatos para o avaliador. Jogo da base curada: Reflex, limitador e
    /// anticheat vêm da base, que vence a detecção em disco.
    pub fn fatos(&self, id: impl Into<String>, base: &BaseJogos) -> GameFacts {
        let curado: Option<&JogoCurado> = base.casar(&self.exe, self.steam_appid);
        GameFacts {
            id: id.into(),
            api: self.api,
            dlss: self.dlss,
            reflex: curado.map_or(self.reflex, |c| Some(c.reflex)),
            anticheat_kernel: curado.map_or(self.anticheat_kernel, |c| Some(c.anticheat_kernel)),
            competitivo: curado.is_some(),
            limitador_nativo: curado.map(|c| c.limitador_nativo),
            jogo_base: curado.map(|c| c.id.clone()),
            orientacoes: curado.map(|c| c.orientacoes.clone()).unwrap_or_default(),
        }
    }
}

/// Resultado de [`varrer`].
#[derive(Debug, Clone, Default)]
pub struct Varredura {
    pub jogos: Vec<JogoEntrada>,
    /// Jogos (ou anticheats) abertos agora. Com algum aberto, nada é gravado.
    pub abertos: Vec<String>,
    /// Scanners que falharam e jogos que não deu para analisar.
    pub avisos: Vec<String>,
}

/// Procura os jogos instalados e analisa os que estão fechados.
pub fn varrer(base: &BaseJogos) -> Varredura {
    let rel = varrer_bibliotecas();
    let mut v = Varredura {
        avisos: rel
            .falhas
            .iter()
            .map(|f| format!("scanner {} falhou: {}", f.launcher, f.erro))
            .collect(),
        ..Varredura::default()
    };
    let processos = match listar_processos() {
        Ok(p) => p,
        Err(e) => {
            // Sem saber o que está aberto, nenhuma pasta de jogo é lida.
            v.avisos.push(e.to_string());
            v.abertos.push("(lista de processos indisponível)".into());
            return v;
        }
    };
    let servicos = ServicosSistema::ler();
    for j in &rel.jogos {
        let mut pasta = None;
        match analisar_com_lista_de_processos(
            j,
            &servicos,
            &[],
            &processos,
            &ProcessosDoSistema,
            &mut pasta,
        ) {
            Ok((AnaliseJogo::Analisado(t), resolvido)) => {
                match entrada_de(resolvido.as_ref().unwrap_or(j), &t) {
                    Some(e) => v.jogos.push(e),
                    None => v
                        .avisos
                        .push(format!("{}: executável principal não encontrado", j.nome)),
                }
            }
            Ok((AnaliseJogo::EmExecucao { exes }, _)) => v.abertos.extend(exes),
            Err(_) => v.avisos.push(format!(
                "{}: análise adiada (jogo possivelmente aberto)",
                j.nome
            )),
        }
    }
    v.abertos.extend(abertos_de(base, &v.jogos, &processos));
    v.abertos.sort_unstable();
    v.abertos.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// Jogos ou anticheats vigiados abertos agora. Erro = lista indisponível.
pub fn jogos_abertos(base: &BaseJogos, jogos: &[JogoEntrada]) -> Result<Vec<String>, String> {
    let processos = listar_processos().map_err(|e| e.to_string())?;
    Ok(abertos_de(base, jogos, &processos))
}

fn abertos_de(
    base: &BaseJogos,
    jogos: &[JogoEntrada],
    processos: &[crate::deteccao::Processo],
) -> Vec<String> {
    let vigiados: Vec<&str> = base
        .processos_vigiados_ref()
        .iter()
        .map(String::as_str)
        .chain(ANTICHEAT_SO_DURANTE_JOGO.iter().copied())
        .chain(jogos.iter().map(|j| j.exe.as_str()))
        .collect();
    em_execucao(processos, &vigiados)
}

/// Converte o resultado da detecção. `None` se não houver exe principal.
fn entrada_de(j: &DetectedGame, t: &GameTraits) -> Option<JogoEntrada> {
    let exe = t.exe_principal.as_ref()?.file_name()?.to_string_lossy();
    let api = match t.api.valor {
        Some(ApiGrafica::Dx9) => Api::Dx9,
        Some(ApiGrafica::Dx11) => Api::Dx11,
        Some(ApiGrafica::Dx12) => Api::Dx12,
        Some(ApiGrafica::Vulkan) => Api::Vulkan,
        Some(ApiGrafica::OpenGl) => Api::OpenGL,
        None => Api::Desconhecida,
    };
    // DLSS presente sem versão legível conta como "tem DLSS".
    let dlss = t.dlss.valor.super_resolution.as_ref().map(|d| {
        d.versao
            .as_deref()
            .and_then(|v| v.parse().ok())
            .unwrap_or_default()
    });
    let mut e = JogoEntrada::new(j.nome.clone(), exe.into_owned());
    e.api = api;
    e.dlss = dlss;
    // Ausência de rastro em disco não prova ausência de Reflex.
    e.reflex = (t.reflex.confianca >= Confianca::Media).then_some(t.reflex.valor);
    e.anticheat_kernel = t.anticheat_kernel().then_some(true);
    e.steam_appid = j.steam_appid();
    Some(e)
}

/// Capacidades da primeira GPU NVIDIA e do monitor principal.
pub fn capacidades<S: DriverStore>(driver: &S) -> Result<Capabilities, String> {
    capacidades_com_exibicao(driver, driver.exibicao())
}

/// Como [`capacidades`], com a exibição já lida.
pub fn capacidades_com_exibicao<S: DriverStore>(
    driver: &S,
    exibicao: InfoExibicao,
) -> Result<Capabilities, String> {
    let gpus = driver.gpus().map_err(|e| e.to_string())?;
    let gpu = gpus.first().ok_or("nenhuma GPU NVIDIA encontrada")?;
    let (arch_id, impl_id) = gpu
        .arch
        .map(|a| (a.architecture, a.implementation))
        .unwrap_or((0, 0));
    let f = crate::deteccao::arch_facts(arch_id, impl_id, &gpu.name);
    let drv = driver.versao_driver().map_err(|e| e.to_string())?;
    Ok(Capabilities {
        arquitetura: Arquitetura::from_nvapi_id(arch_id),
        tem_tensor_cores: f.tensor_cores,
        tensor_fp8: f.tensor_fp8,
        frame_gen: f.frame_gen,
        mfg: f.mfg,
        rebar_suportado: f.rebar_suportado,
        rebar_ativo: None,
        vram_mb: gpu.vram_kib.map_or(0, |k| k / 1024),
        driver_version: Versao::new(drv.major(), drv.minor(), 0, 0),
        refresh_mhz: exibicao.refresh_mhz,
        vrr: EstadoVrr {
            possivel: exibicao.vrr_possivel,
            ativo: exibicao.vrr_ativo,
        },
    })
}

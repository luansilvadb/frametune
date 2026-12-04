//! Saída da execução, no contrato do `nvt-cena`: o resumo
//! ([`nvt_cena::Resumo`], uma linha JSON no stdout por
//! [`nvt_cena::linha_resumo`]) e o `.quadros` ([`nvt_cena::gravar_quadros`]).

use std::fs::File;

use nvt_cena::contrato::SIMULADOR;
use nvt_cena::{
    CENA_BEVY, LATENCIA_PADRAO, Opcoes, PIPELINE_PADRAO, Resumo, SEMENTE_PADRAO, gravar_quadros,
    linha_resumo,
};
use windows_sys::Win32::Gaming::HasExpandedResources;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetPriorityClass,
};

use crate::janela::{PRESENT_MODE, nome_do_modo};
use crate::registro::{Comum, Fim, na_janela, qpc_freq};

/// O processo, como o `nvt-medir` lê do resumo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processo {
    /// Id do processo.
    pub pid: u32,
    /// Nome do executável.
    pub exe: String,
    /// Classe de prioridade.
    pub prioridade: u32,
    /// Recursos de jogo do Windows (`HasExpandedResources`).
    pub recursos_jogo: Option<bool>,
}

/// Lê o processo atual.
pub fn processo() -> Processo {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let mut recursos = 0;
    // SAFETY: consultas sobre o próprio processo; `recursos` é um BOOL vivo.
    let (pid, prioridade, hr) = unsafe {
        (
            GetCurrentProcessId(),
            GetPriorityClass(GetCurrentProcess()),
            HasExpandedResources(&mut recursos),
        )
    };
    Processo {
        pid,
        exe,
        prioridade,
        recursos_jogo: (hr >= 0).then_some(recursos != 0),
    }
}

/// Texto da cena: [`CENA_BEVY`] com os padrões; com latência, pipeline ou
/// semente diferentes, um texto que não se confunde com ela.
pub fn cena(o: &Opcoes) -> String {
    if (o.latencia, o.pipeline, o.semente) == (LATENCIA_PADRAO, PIPELINE_PADRAO, SEMENTE_PADRAO) {
        CENA_BEVY.into()
    } else {
        format!(
            "nvt-bevy 1 (cidade procedural, semente {}, latência {}, pipeline {})",
            o.semente,
            o.latencia,
            if o.pipeline { "ligado" } else { "desligado" }
        )
    }
}

/// O resumo da execução.
pub fn resumo(
    o: &Opcoes,
    fim: &Fim,
    frames: u64,
    adaptador: String,
    p: Processo,
    qpc_freq: i64,
) -> Resumo {
    Resumo {
        simulador: SIMULADOR.into(),
        cena: cena(o),
        api: o.api.nome().into(),
        adaptador,
        inicio_ms: fim.inicio_ms,
        frames,
        segundos: o.segundos,
        largura: fim.largura,
        altura: fim.altura,
        hz: fim.hz,
        variantes: o.variantes,
        present_mode_pedido: format!("{PRESENT_MODE:?}"),
        janela: nome_do_modo(o).into(),
        latencia: o.latencia,
        pipeline: o.pipeline,
        primeiro_plano: fim.primeiro_plano,
        ciclo: o.ciclo,
        aquecer: o.aquecer,
        semente: o.semente,
        pid: p.pid,
        exe: p.exe,
        prioridade: p.prioridade,
        recursos_jogo: p.recursos_jogo,
        qpc_freq,
        qpc_t0: fim.qpc_t0,
        qpc_fim: fim.qpc_fim,
    }
}

/// Depois do `App`: grava o `.quadros` e devolve a linha do resumo.
pub fn concluir(o: &Opcoes, comum: &Comum) -> Result<String, String> {
    if let Some(erro) = comum.erro() {
        return Err(erro);
    }
    let fim = comum
        .fim()
        .ok_or("a janela fechou antes do fim da medição")?;
    let quadros = na_janela(&comum.quadros(), fim.qpc_t0, fim.qpc_fim);
    if quadros.is_empty() {
        return Err("nenhum quadro registrado na janela medida".into());
    }
    if let Some(arquivo) = &o.quadros {
        let erro = |e: std::io::Error| format!("{}: {e}", arquivo.display());
        gravar_quadros(File::create(arquivo).map_err(erro)?, &quadros).map_err(erro)?;
    }
    let r = resumo(
        o,
        &fim,
        quadros.len() as u64,
        comum.adaptador(),
        processo(),
        qpc_freq(),
    );
    Ok(linha_resumo(&r))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn com(args: &[&str]) -> Opcoes {
        nvt_cena::opcoes(args.iter().copied()).unwrap()
    }

    #[test]
    fn resumo_no_contrato() {
        let o = com(&["--ciclo", "6"]);
        let fim = Fim {
            inicio_ms: 812.4,
            qpc_t0: 123_456_789,
            qpc_fim: 243_456_789,
            primeiro_plano: 1.0,
            hz: Some(240),
            largura: 1920,
            altura: 1080,
        };
        let p = Processo {
            pid: 4242,
            exe: "nvt-bevy.exe".into(),
            prioridade: 32,
            recursos_jogo: Some(false),
        };
        let r = resumo(&o, &fim, 5321, "GPU de teste".into(), p, 10_000_000);
        // Os mesmos valores do fixture do contrato dão a mesma linha.
        let fixture = include_str!("../../nvt-cena/contrato/resumo-bevy.json");
        assert_eq!(linha_resumo(&r), fixture.trim_end());
    }

    #[test]
    fn cena_padrao_e_a_do_contrato() {
        assert_eq!(cena(&com(&[])), CENA_BEVY);
        assert_eq!(cena(&com(&["--api", "vulkan", "--janela"])), CENA_BEVY);
        for args in [
            &["--latencia", "1"][..],
            &["--pipeline"],
            &["--semente", "2"],
        ] {
            assert_ne!(cena(&com(args)), CENA_BEVY, "{args:?}");
        }
    }

    #[test]
    fn processo_atual() {
        let p = processo();
        assert_eq!(p.pid, std::process::id());
        assert!(!p.exe.is_empty());
        assert!(p.prioridade > 0);
    }
}

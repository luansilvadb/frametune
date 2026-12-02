//! Textos da janela e o veredito do estado (funções puras, testáveis sem
//! GPUI).

use nv_tuner::app::{Painel, Recusa};
use nv_tuner::motor::Resultado;
use nv_tuner::nucleo::{Orientacao, Qualidade, Sincronismo};

pub const TITULO_JANELA: &str = "nv-tuner";

pub const ROTULO_SINCRONISMO: &str = "Sincronismo de tela";
pub const ROTULO_PERFIL: &str = "Perfil";
pub const ROTULO_LIMITE: &str = "Limite de FPS";
pub const ROTULO_JOGOS: &str = "Jogos";

pub const SINCRONISMO: [(Sincronismo, &str); 3] = [
    (Sincronismo::SemSync, "Desligado"),
    (Sincronismo::GSync, "G-SYNC"),
    (Sincronismo::VSync, "V-Sync"),
];

pub const QUALIDADE: [(Qualidade, &str); 3] = [
    (Qualidade::Desempenho, "Desempenho máximo"),
    (Qualidade::Equilibrado, "Equilibrado"),
    (Qualidade::Fidelidade, "Alta fidelidade"),
];

pub const LIMITES: [(Option<u32>, &str); 6] = [
    (None, "Sem limite"),
    (Some(60), "60"),
    (Some(120), "120"),
    (Some(144), "144"),
    (Some(165), "165"),
    (Some(240), "240"),
];

pub const BOTAO_APLICAR: &str = "Aplicar agora";
pub const BOTAO_RELIGAR: &str = "Voltar a ajustar";
pub const BOTAO_DESFAZER: &str = "Desfazer tudo";
pub const BOTAO_CONFIRMAR_DESFAZER: &str = "Sim, desfazer";
pub const BOTAO_CANCELAR: &str = "Cancelar";
pub const BOTAO_ATUALIZAR: &str = "Atualizar";
pub const CONFIRMAR_DESFAZER: &str = "Tudo o que o nv-tuner mudou no driver volta ao valor de antes, \
     e os ajustes ficam desligados até você clicar em “Voltar a ajustar”.";
pub const NENHUM_JOGO: &str = "Nenhum jogo encontrado.";

/// Estado geral mostrado no topo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Veredito {
    Lendo,
    SemDriver(String),
    Desligado,
    JogoAberto(Vec<String>),
    Pendente(usize),
    Otimizado,
}

pub fn veredito(p: Option<&Painel>) -> Veredito {
    let Some(p) = p else {
        return Veredito::Lendo;
    };
    if let Some(e) = &p.erro_driver {
        Veredito::SemDriver(e.clone())
    } else if !p.ligado {
        Veredito::Desligado
    } else if p.pendentes > 0 && !p.abertos.is_empty() {
        Veredito::JogoAberto(p.abertos.clone())
    } else if p.pendentes > 0 {
        Veredito::Pendente(p.pendentes)
    } else {
        Veredito::Otimizado
    }
}

impl Veredito {
    pub fn titulo(&self) -> String {
        match self {
            Self::Lendo => "Lendo o driver e os jogos…".into(),
            Self::SemDriver(_) => "Driver NVIDIA não encontrado".into(),
            Self::Desligado => "Os ajustes estão desligados".into(),
            Self::JogoAberto(_) => "Feche o jogo para ajustar".into(),
            Self::Pendente(1) => "1 ajuste para aplicar".into(),
            Self::Pendente(n) => format!("{n} ajustes para aplicar"),
            Self::Otimizado => "Seu PC está otimizado".into(),
        }
    }

    pub fn detalhe(&self) -> String {
        match self {
            Self::Lendo => String::new(),
            Self::SemDriver(e) => format!("Instale ou atualize o driver da NVIDIA ({e})."),
            Self::Desligado => "Nada é mudado no driver até você religar.".into(),
            Self::JogoAberto(j) => format!(
                "Com jogo aberto, o nv-tuner não mexe no driver ({}).",
                j.join(", ")
            ),
            Self::Pendente(_) => "O driver está diferente do recomendado para este PC.".into(),
            Self::Otimizado => {
                "O driver está com os ajustes recomendados. A cada logon o nv-tuner confere de novo."
                    .into()
            }
        }
    }
}

/// Situação de um jogo na lista.
pub fn status_jogo(ajustes: usize, pendentes: usize) -> String {
    match (ajustes, pendentes) {
        (0, _) => "Usa os ajustes gerais".into(),
        (_, 0) => "Otimizado".into(),
        (_, 1) => "1 ajuste para aplicar".into(),
        (_, n) => format!("{n} ajustes para aplicar"),
    }
}

/// Mensagem depois de uma ação.
pub fn resultado(r: &Result<Resultado, Recusa>) -> String {
    match r {
        Ok(r) if r.falhas.is_empty() && r.confirmadas == 0 => "Nada a mudar.".into(),
        Ok(r) if r.falhas.is_empty() => format!("Pronto: {} ajuste(s) no driver.", r.confirmadas),
        Ok(r) => format!(
            "{} ajuste(s) feitos; não deu certo: {}",
            r.confirmadas,
            r.falhas.join("; ")
        ),
        Err(Recusa::JogoAberto(j)) => format!(
            "Nada foi mudado: feche o jogo ({}) e clique em “{BOTAO_APLICAR}”.",
            j.join(", ")
        ),
        Err(Recusa::Desligado) => "Os ajustes estão desligados.".into(),
        Err(e) => format!("Não deu certo: {e}"),
    }
}

/// Orientação “faça no jogo”.
pub fn orientacao(o: Orientacao) -> &'static str {
    match o {
        Orientacao::ReflexOn => "Ligue o NVIDIA Reflex em On (Ativado) nas opções de vídeo.",
        Orientacao::ReflexOnBoost => "Ligue o NVIDIA Reflex em On + Boost (Ativado + Turbo).",
        Orientacao::ReduceBuffering => {
            "Se preferir não usar o Reflex, ative “Reduzir buffer” (Reduce Buffering)."
        }
        Orientacao::LimitadorDoJogo => {
            "Limite o FPS no próprio jogo, num valor que a máquina mantenha estável."
        }
        Orientacao::SemLimiteComReflex => {
            "Com o Reflex ligado, deixe o FPS sem limite no jogo: o Reflex já segura a fila."
        }
        Orientacao::TelaCheia => "Use tela cheia (não janela nem janela sem bordas).",
        Orientacao::VsyncJogoOff => "Desligue o V-Sync nas opções do jogo.",
        Orientacao::VsyncDriverComGsync => {
            "Desligue o V-Sync no jogo: com G-SYNC, o app já liga o V-Sync no driver."
        }
        Orientacao::FpsMaxLaunchEa => {
            "No EA app, em Propriedades > Opções de inicialização avançadas, use +fps_max 0 \
             com o Reflex ligado (ou um teto estável, ex.: +fps_max 200)."
        }
        Orientacao::FpsMaxPadraoBaixo => {
            "O limite padrão é de 120 FPS: aumente-o no menu de vídeo ou use +fps_max nas \
             opções de inicialização da Steam."
        }
        Orientacao::OneFrameThreadLagOff => {
            "Desligue “One Frame Thread Lag” no menu de vídeo (menos latência, um pouco menos \
             de FPS)."
        }
        Orientacao::ResolucaoAdaptativaOff => {
            "Desligue a resolução adaptativa (Adaptive Resolution FPS Target = 0)."
        }
        Orientacao::ModoPerformanceOpcional => {
            "Opcional: o modo de renderização Performance tem menos latência, mas reduz a \
             qualidade visual."
        }
        Orientacao::FpsLimitCpu100 => {
            "Se a CPU fica em 100%, ative o limite de FPS do jogo (FPSLimit), como orienta a \
             Ubisoft."
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn painel() -> Painel {
        Painel {
            ligado: true,
            ..Painel::default()
        }
    }

    #[test]
    fn ordem_do_veredito() {
        assert_eq!(veredito(None), Veredito::Lendo);
        let mut p = painel();
        assert_eq!(veredito(Some(&p)), Veredito::Otimizado);
        p.pendentes = 2;
        assert_eq!(veredito(Some(&p)), Veredito::Pendente(2));
        p.abertos = vec!["cs2.exe".into()];
        assert!(matches!(veredito(Some(&p)), Veredito::JogoAberto(_)));
        p.ligado = false;
        assert_eq!(veredito(Some(&p)), Veredito::Desligado);
        p.erro_driver = Some("x".into());
        assert!(matches!(veredito(Some(&p)), Veredito::SemDriver(_)));
    }

    #[test]
    fn jogo_aberto_sem_pendencia_continua_otimizado() {
        let mut p = painel();
        p.abertos = vec!["cs2.exe".into()];
        assert_eq!(veredito(Some(&p)), Veredito::Otimizado);
    }

    #[test]
    fn toda_orientacao_tem_texto() {
        for o in Orientacao::TODAS {
            assert!(orientacao(o).ends_with('.'), "{o:?}");
        }
    }

    #[test]
    fn limites_validos_no_catalogo() {
        let regras = nv_tuner::nucleo::ConjuntoRegras::embutido().unwrap();
        let def = regras.catalogo.get("limite_fps").unwrap();
        for (l, _) in LIMITES {
            if let Some(l) = l {
                assert!(def.aceita(l), "{l}");
            }
        }
    }

    #[test]
    fn mensagens() {
        assert_eq!(resultado(&Ok(Resultado::default())), "Nada a mudar.");
        let r = Resultado {
            confirmadas: 3,
            falhas: vec![],
        };
        assert!(resultado(&Ok(r)).contains('3'));
        assert!(resultado(&Err(Recusa::JogoAberto(vec!["a.exe".into()]))).contains("a.exe"));
    }
}

//! Textos da janela e o veredito do estado (funções puras, testáveis sem
//! GPUI).

use nv_tuner::app::{Painel, Recusa};
use nv_tuner::motor::Resultado;
use nv_tuner::nucleo::Orientacao;

pub const TITULO_JANELA: &str = "FrameTune";

pub const SECAO_AJUSTES: &str = "Ajustes do driver";
pub const ROTULO_LIMITE: &str = "Limite de FPS";
pub const DESCRICAO_LIMITE: &str = "Vale para todos os jogos.";
pub const ROTULO_JOGOS: &str = "Jogos";
pub const ROTULO_TELA: &str = "Tela";
pub const AVISO_TELA: &str = "Ao aplicar, a tela pode piscar uma vez.";
pub const FACA_NO_JOGO: &str = "Faça no jogo";
pub const TITULO_ATUALIZACAO: &str = "Atualização disponível";
pub const TITULO_CONFIRMAR: &str = "Desfazer tudo?";

pub const LIMITES: [(Option<u32>, &str); 6] = [
    (None, "Sem limite"),
    (Some(60), "60"),
    (Some(120), "120"),
    (Some(144), "144"),
    (Some(165), "165"),
    (Some(240), "240"),
];

pub const BOTAO_APLICAR: &str = "Aplicar agora";
pub const BOTAO_OCUPADO: &str = "Aguarde…";
pub const BOTAO_RELIGAR: &str = "Voltar a ajustar";
pub const BOTAO_DESFAZER: &str = "Desfazer tudo";
pub const BOTAO_CONFIRMAR_DESFAZER: &str = "Sim, desfazer";
pub const BOTAO_CANCELAR: &str = "Cancelar";
pub const BOTAO_ATUALIZAR: &str = "Atualizar";
pub const CONFIRMAR_DESFAZER: &str = "Tudo o que o FrameTune mudou no driver, na tela (taxa de \
     atualização e faixa de cor) e no Windows volta ao valor de antes. Os ajustes ficam \
     desligados até você clicar em “Voltar a ajustar”.";
pub const NENHUM_JOGO: &str = "Nenhum jogo encontrado";
pub const NENHUM_JOGO_DETALHE: &str = "Os ajustes do driver valem mesmo assim para qualquer jogo.";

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
            Self::SemDriver(_) => {
                "Instale ou atualize o driver da NVIDIA e abra o FrameTune de novo.".into()
            }
            Self::Desligado => "Nada é mudado no driver até você religar.".into(),
            Self::JogoAberto(_) => {
                "Com um jogo aberto, o FrameTune não mexe no driver. Aberto agora:".into()
            }
            Self::Pendente(_) => {
                "O driver ou a tela estão diferentes do recomendado para este PC.".into()
            }
            Self::Otimizado => {
                "O driver está com os ajustes recomendados. A cada logon o FrameTune confere de novo."
                    .into()
            }
        }
    }
}

/// Ajuste de tela pendente, com a primeira letra maiúscula e ponto final.
pub fn ajuste_tela(descricao: &str) -> String {
    let mut c = descricao.chars();
    match c.next() {
        Some(p) => format!("{}{}.", p.to_uppercase(), c.as_str()),
        None => String::new(),
    }
}

/// Situação de um jogo na lista: (texto, otimizado?).
///
/// Um jogo sem ajustes próprios roda com o perfil global: está otimizado
/// quando o global está em dia.
pub fn status_jogo(ajustes: usize, pendentes: usize, pendentes_globais: usize) -> (String, bool) {
    match (ajustes, pendentes) {
        (0, _) if pendentes_globais == 0 => ("Otimizado".into(), true),
        (0, _) => ("Ajustes gerais para aplicar".into(), false),
        (_, 0) => ("Otimizado".into(), true),
        (_, 1) => ("1 ajuste para aplicar".into(), false),
        (_, n) => (format!("{n} ajustes para aplicar"), false),
    }
}

/// Tom de uma faixa de aviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    Info,
    Sucesso,
    Aviso,
    Erro,
}

/// Mensagem depois de uma ação (faixa sob o status).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensagem {
    pub tom: Tom,
    /// Título em negrito; vazio quando o texto basta.
    pub titulo: &'static str,
    pub texto: String,
}

impl Mensagem {
    pub fn erro(texto: impl Into<String>) -> Self {
        Self {
            tom: Tom::Erro,
            titulo: "Não deu certo",
            texto: texto.into(),
        }
    }
}

fn aplicados(n: usize) -> String {
    if n == 1 {
        "1 ajuste aplicado".into()
    } else {
        format!("{n} ajustes aplicados")
    }
}

/// Mensagem depois de uma ação. A lista de processos de um jogo aberto não
/// se repete aqui: o status já a mostra.
pub fn resultado(r: &Result<Resultado, Recusa>) -> Mensagem {
    let m = |tom, titulo, texto: String| Mensagem { tom, titulo, texto };
    match r {
        Ok(r) if r.falhas.is_empty() && r.confirmadas == 0 => {
            m(Tom::Info, "", "Nada a mudar.".into())
        }
        Ok(r) if r.falhas.is_empty() => m(
            Tom::Sucesso,
            "Pronto",
            format!("{} no driver.", aplicados(r.confirmadas)),
        ),
        Ok(r) => m(
            Tom::Aviso,
            "Em parte",
            format!(
                "{}; não deu certo: {}",
                aplicados(r.confirmadas),
                r.falhas.join("; ")
            ),
        ),
        Err(Recusa::JogoAberto(_)) => m(
            Tom::Aviso,
            "Nada foi mudado",
            format!("Feche o jogo e clique em “{BOTAO_APLICAR}”."),
        ),
        Err(Recusa::Desligado) => m(Tom::Info, "", "Os ajustes estão desligados.".into()),
        Err(e) => Mensagem::erro(e.to_string()),
    }
}

/// "turing · driver 621.40" → "NVIDIA Turing · Driver 621.40".
pub fn gpu(texto: &str) -> String {
    let partes: Vec<String> = texto
        .split(" · ")
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(i) => format!("{}{}", i.to_uppercase(), c.as_str()),
                None => String::new(),
            }
        })
        .collect();
    format!("NVIDIA {}", partes.join(" · "))
}

/// Sigla do jogo: iniciais das palavras (até 3) ou as duas primeiras letras.
pub fn sigla(nome: &str) -> String {
    let palavras: Vec<&str> = nome.split_whitespace().collect();
    let s: String = if palavras.len() > 1 {
        palavras
            .iter()
            .filter_map(|p| p.chars().find(|c| c.is_alphanumeric()))
            .take(3)
            .collect()
    } else {
        nome.chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect()
    };
    s.to_uppercase()
}

/// Linha de apoio sob o nome do jogo.
pub fn dicas_jogo(n: usize) -> String {
    match n {
        0 => "Nada a fazer no jogo".into(),
        1 => "1 dica para fazer no jogo".into(),
        n => format!("{n} dicas para fazer no jogo"),
    }
}

pub const BUSCAR_JOGO: &str = "Buscar jogo";

/// Tira acentos e caixa para comparar nomes.
fn normalizar(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            c => c,
        })
        .collect::<String>()
        .to_lowercase()
}

/// O jogo entra na lista filtrada? Busca vazia mostra todos.
pub fn combina(nome: &str, busca: &str) -> bool {
    let busca = normalizar(busca.trim());
    busca.is_empty() || normalizar(nome).contains(&busca)
}

/// Cartão quando a busca não acha nada.
pub fn sem_resultado(busca: &str) -> String {
    format!("Nenhum jogo com “{busca}”")
}

/// "3 encontrados" ao lado de "Jogos"; durante a busca, "1 de 3".
pub fn contagem_jogos(total: usize, achados: usize, buscando: bool) -> String {
    if buscando {
        return format!("{achados} de {total}");
    }
    match total {
        0 => String::new(),
        1 => "1 encontrado".into(),
        n => format!("{n} encontrados"),
    }
}

/// Etiqueta do cartão de tela.
pub fn tela_pendente(n: usize) -> String {
    format!("{n} para aplicar")
}

/// Texto da faixa de atualização.
/// Versão deste executável, discreta na barra de título.
pub fn versao_app() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

pub fn versao_disponivel(versao: &str) -> String {
    format!("A versão {versao} do FrameTune está pronta para instalar.")
}

/// Detalhe do erro do driver, em legenda.
pub fn detalhe_erro(e: &str) -> String {
    format!("Detalhe: {e}")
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
        let nada = resultado(&Ok(Resultado::default()));
        assert_eq!(
            (nada.tom, nada.texto.as_str()),
            (Tom::Info, "Nada a mudar.")
        );
        let r = Resultado {
            confirmadas: 3,
            falhas: vec![],
        };
        let ok = resultado(&Ok(r));
        assert_eq!(ok.tom, Tom::Sucesso);
        assert_eq!(ok.texto, "3 ajustes aplicados no driver.");
        let aberto = resultado(&Err(Recusa::JogoAberto(vec!["a.exe".into()])));
        assert_eq!(aberto.tom, Tom::Aviso);
        assert!(!aberto.texto.contains("a.exe"), "a lista já está no status");
    }

    #[test]
    fn formatos_da_lista() {
        assert_eq!(
            gpu("turing · driver 621.40"),
            "NVIDIA Turing · Driver 621.40"
        );
        assert_eq!(sigla("Marvel Rivals"), "MR");
        assert_eq!(sigla("Teamfight Tactics"), "TT");
        assert_eq!(sigla("Counter-Strike 2"), "C2");
        assert_eq!(sigla("WARDOGS"), "WA");
        assert_eq!(
            status_jogo(2, 1, 0),
            ("1 ajuste para aplicar".into(), false)
        );
        assert_eq!(status_jogo(0, 0, 0), ("Otimizado".into(), true));
        assert_eq!(
            status_jogo(0, 0, 2),
            ("Ajustes gerais para aplicar".into(), false)
        );
        assert_eq!(dicas_jogo(2), "2 dicas para fazer no jogo");
        assert_eq!(contagem_jogos(3, 3, false), "3 encontrados");
        assert_eq!(contagem_jogos(4, 1, true), "1 de 4");
        assert!(combina("Marvel Rivals", "  rIVA "));
        assert!(combina("Pokémon", "pokemon"));
        assert!(combina("WARDOGS", ""));
        assert!(!combina("WARDOGS", "lol"));
    }
}

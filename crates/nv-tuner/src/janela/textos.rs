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
pub const FACA_NO_JOGO: &str = "No jogo";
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

// Sem placa NVIDIA: só o Windows é ajustado.
pub const SEM_NVIDIA: &str = "Sem placa NVIDIA: o driver não é ajustado";
pub const CONFIRMAR_DESFAZER_SEM_NVIDIA: &str = "Tudo o que o FrameTune mudou no Windows volta ao \
     valor de antes. Os ajustes ficam desligados até você clicar em “Voltar a ajustar”.";
pub const NENHUM_JOGO_DETALHE_SEM_NVIDIA: &str =
    "Os ajustes do Windows valem mesmo assim para qualquer jogo.";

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
            Self::Lendo => "Lendo o PC e os jogos…".into(),
            Self::SemDriver(_) => "Driver NVIDIA não encontrado".into(),
            Self::Desligado => "Os ajustes estão desligados".into(),
            Self::JogoAberto(_) => "Feche o jogo para ajustar".into(),
            Self::Pendente(1) => "1 ajuste para aplicar".into(),
            Self::Pendente(n) => format!("{n} ajustes para aplicar"),
            Self::Otimizado => "Seu PC está otimizado".into(),
        }
    }

    pub fn detalhe(&self, sem_nvidia: bool) -> String {
        match self {
            Self::Lendo => String::new(),
            Self::SemDriver(_) => {
                "Instale ou atualize o driver da NVIDIA e abra o FrameTune de novo.".into()
            }
            Self::Desligado if sem_nvidia => "Nada é mudado no Windows até você religar.".into(),
            Self::Desligado => "Nada é mudado no driver até você religar.".into(),
            Self::JogoAberto(_) if sem_nvidia => {
                "Com um jogo aberto, o FrameTune não mexe no Windows. Aberto agora:".into()
            }
            Self::JogoAberto(_) => {
                "Com um jogo aberto, o FrameTune não mexe no driver. Aberto agora:".into()
            }
            Self::Pendente(_) if sem_nvidia => {
                "O Windows está diferente do recomendado para este PC.".into()
            }
            Self::Pendente(_) => {
                "O driver ou a tela estão diferentes do recomendado para este PC.".into()
            }
            Self::Otimizado if sem_nvidia => {
                "O Windows está com os ajustes recomendados. A cada logon o FrameTune confere de novo."
                    .into()
            }
            Self::Otimizado => {
                "O driver está com os ajustes recomendados. O FrameTune confere de novo a cada logon e depois de um driver novo."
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
/// quando o global está em dia. Um valor gravado a corrigir no perfil dele
/// conta como pendente, mesmo sem ajuste no plano.
pub fn status_jogo(ajustes: usize, pendentes: usize, pendentes_globais: usize) -> (String, bool) {
    match (ajustes, pendentes) {
        (0, 0) if pendentes_globais == 0 => ("Otimizado".into(), true),
        (0, 0) => ("Ajustes gerais para aplicar".into(), false),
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
pub fn resultado(r: &Result<Resultado, Recusa>, sem_nvidia: bool) -> Mensagem {
    let onde = if sem_nvidia { "Windows" } else { "driver" };
    let m = |tom, titulo, texto: String| Mensagem { tom, titulo, texto };
    match r {
        Ok(r) if r.falhas.is_empty() && r.confirmadas == 0 => {
            m(Tom::Info, "", "Nada a mudar.".into())
        }
        Ok(r) if r.falhas.is_empty() => m(
            Tom::Sucesso,
            "Pronto",
            format!("{} no {onde}.", aplicados(r.confirmadas)),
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

/// Linha do hardware sob o status: a GPU e o driver, ou a falta de placa.
pub fn linha_gpu(p: &Painel) -> Option<String> {
    if p.sem_nvidia {
        return Some(SEM_NVIDIA.into());
    }
    p.gpu.as_deref().map(gpu)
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
        0 => "Sem dicas".into(),
        1 => "1 dica".into(),
        n => format!("{n} dicas"),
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

/// Dica sobre o jogo: informa a troca, sem dar ordem.
pub fn orientacao(o: Orientacao) -> &'static str {
    match o {
        Orientacao::ReflexOn => {
            "NVIDIA Reflex em On reduz a latência; em alguns jogos, o 1% low cai um pouco. \
             On + Boost não mostrou ganho consistente."
        }
    }
}

#[cfg(test)]
mod testes {
    use nv_tuner::deteccao::part_number::Ddr;
    use nv_tuner::deteccao::xmp::XmpDesligado;

    use super::*;

    #[test]
    fn jogo_sem_ajuste_no_plano_mostra_a_correcao_pendente() {
        assert_eq!(
            status_jogo(0, 2, 0),
            ("2 ajustes para aplicar".into(), false)
        );
        assert_eq!(
            status_jogo(0, 1, 3),
            ("1 ajuste para aplicar".into(), false)
        );
        assert_eq!(status_jogo(0, 0, 0), ("Otimizado".into(), true));
        assert!(!status_jogo(0, 0, 1).1);
    }

    #[test]
    fn sem_nvidia_e_o_estado_normal_sem_falar_em_driver() {
        let mut p = Painel {
            ligado: true,
            sem_nvidia: true,
            ..Painel::default()
        };
        let v = veredito(Some(&p));
        assert_eq!(v, Veredito::Otimizado);
        assert!(!v.detalhe(true).contains("driver"));
        assert_eq!(linha_gpu(&p).as_deref(), Some(SEM_NVIDIA));
        p.pendentes = 1;
        let v = veredito(Some(&p));
        assert_eq!(v.titulo(), "1 ajuste para aplicar");
        assert!(!v.detalhe(true).contains("driver"));
        let feito = Ok(Resultado {
            confirmadas: 1,
            falhas: Vec::new(),
        });
        assert_eq!(
            resultado(&feito, true).texto,
            "1 ajuste aplicado no Windows."
        );
    }

    #[test]
    fn a_guia_da_bios_nao_muda_o_veredito() {
        let p = Painel {
            ligado: true,
            xmp: Some(XmpDesligado {
                ddr: Ddr::Ddr4,
                atual: 2133,
                vendida: 3200,
            }),
            ..Painel::default()
        };
        assert_eq!(veredito(Some(&p)), Veredito::Otimizado);
    }

    #[test]
    fn com_nvidia_a_linha_mostra_a_gpu() {
        let p = Painel {
            gpu: Some("turing · driver 621.40".into()),
            ..Painel::default()
        };
        assert_eq!(
            linha_gpu(&p).as_deref(),
            Some("NVIDIA Turing · Driver 621.40")
        );
    }
}

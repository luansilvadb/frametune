//! Tema visual: Windows 11 (Fluent) escuro fixo, destaque ciano do logo e
//! Segoe UI Variable.
//!
//! As cores ficam aqui como `u32` (0xRRGGBB) para os testes as conferirem
//! sem depender do GPUI; [`aplicar`] as copia para o tema global do
//! gpui-component.

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

// ---------------------------------------------------------------------------
// Cores (Fluent escuro)
// ---------------------------------------------------------------------------

/// Ciano do logo (`assets/logo.svg`), única cor de destaque.
pub const DESTAQUE: u32 = 0x38C8F0;
pub const DESTAQUE_HOVER: u32 = 0x5CD3F3;
pub const DESTAQUE_ATIVO: u32 = 0x22AFD8;
/// Texto sobre o destaque (botão de destaque).
pub const TEXTO_SOBRE_DESTAQUE: u32 = 0x001B24;
/// Fundo de ícone de status em tom de destaque.
pub const DESTAQUE_SUAVE: u32 = 0x23414C;

/// Fundo da janela (o tom do Mica escuro).
pub const FUNDO: u32 = 0x1F2024;
/// Cartões (SettingsCard).
pub const SUPERFICIE: u32 = 0x2A2B2F;
/// Área recolhível dentro de um cartão.
pub const SUPERFICIE_SUB: u32 = 0x26272B;
/// Borda dos cartões.
pub const BORDA_CARTAO: u32 = 0x1A1B1E;
/// Botão padrão e etiquetas.
pub const CONTROLE: u32 = 0x34353A;
pub const CONTROLE_HOVER: u32 = 0x3C3D42;
pub const CONTROLE_BORDA: u32 = 0x45464B;
/// Item escolhido no seletor e siglas dos jogos.
pub const SELECIONADO: u32 = 0x3A3B40;
pub const SELECIONADO_BORDA: u32 = 0x4A4B50;
/// Trilho do seletor e borda da janela.
pub const TRILHO_BORDA: u32 = 0x3B3C40;
/// Esqueleto do carregamento.
pub const ESQUELETO: u32 = 0x2E2F33;

pub const TEXTO: u32 = 0xFFFFFF;
pub const TEXTO_SECUNDARIO: u32 = 0xC9C9CC;
pub const TEXTO_TERCIARIO: u32 = 0x9D9DA3;

/// Cores de status do Fluent escuro.
pub const SUCESSO: u32 = 0x6CCB5F;
pub const SUCESSO_SUAVE: u32 = 0x25352A;
pub const AVISO: u32 = 0xFCE100;
pub const AVISO_SUAVE: u32 = 0x3A3820;
pub const ERRO: u32 = 0xFF99A4;
pub const ERRO_SUAVE: u32 = 0x40292D;
pub const NEUTRO_SUAVE: u32 = 0x313236;
/// Fundo das faixas de aviso (InfoBar).
pub const INFO_FUNDO: u32 = 0x22343D;
pub const SUCESSO_FUNDO: u32 = 0x2C3A2A;
pub const AVISO_FUNDO: u32 = 0x3A3824;
pub const ERRO_FUNDO: u32 = 0x442A2E;

/// Véu atrás da caixa de diálogo.
pub const VEU: u32 = 0x000000;
pub const VEU_ALFA: f32 = 0.45;

// ---------------------------------------------------------------------------
// Fonte
// ---------------------------------------------------------------------------

/// Fonte preferida (Windows 11).
pub const FONTE: &str = "Segoe UI Variable";
/// Nomes da família variável como o DirectWrite pode listá-la.
const FONTE_VARIANTES: [&str; 2] = [FONTE, "Segoe UI Variable Text"];
/// Queda (Windows 10).
pub const FONTE_QUEDA: &str = "Segoe UI";
/// Fonte dos nomes de processo.
pub const FONTE_MONO: &str = "Cascadia Mono";

/// Escolhe a família entre as instaladas: Segoe UI Variable, senão Segoe UI.
pub fn escolher_fonte<S: AsRef<str>>(instaladas: &[S]) -> &'static str {
    FONTE_VARIANTES
        .into_iter()
        .find(|f| {
            instaladas
                .iter()
                .any(|i| i.as_ref().eq_ignore_ascii_case(f))
        })
        .unwrap_or(FONTE_QUEDA)
}

// ---------------------------------------------------------------------------
// Tipografia (px) e espaçamento (px)
// ---------------------------------------------------------------------------

/// Escala do Windows 11: Subtitle 20, Body 14, Caption 12.
pub const TAM_SUBTITULO: f32 = 20.;
pub const TAM_CORPO: f32 = 14.;
pub const TAM_LEGENDA: f32 = 12.;

pub const ESP_1: f32 = 4.;
pub const ESP_2: f32 = 8.;
pub const ESP_3: f32 = 12.;
pub const ESP_4: f32 = 16.;
pub const ESP_5: f32 = 20.;
pub const ESP_6: f32 = 24.;
pub const ESP_9: f32 = 36.;

/// Controles (botões, itens do seletor).
pub const RAIO: f32 = 4.;
/// Cartão de status e caixa de diálogo.
pub const RAIO_GRANDE: f32 = 8.;
/// Espaço entre os cartões de um grupo (Configurações do Windows).
pub const VAO_GRUPO: f32 = 2.;
pub const ALTURA_BARRA: f32 = 32.;
pub const ALTURA_BOTAO: f32 = 32.;
pub const ALTURA_SEGMENTO: f32 = 28.;
pub const ALTURA_LINHA: f32 = 64.;
pub const LARGURA_JANELA: f32 = 860.;
/// Altura inicial; depois a janela se ajusta ao conteúdo.
pub const ALTURA_JANELA: f32 = 760.;
/// Menor altura da janela, ao se ajustar ou ao ser encolhida à mão: cabe a
/// parte fixa (status, ajustes, busca) e uns dois jogos da lista.
pub const ALTURA_MINIMA: f32 = 540.;
/// Menor largura da janela: cabem o seletor de FPS e o campo de busca.
pub const LARGURA_MINIMA: f32 = 640.;

/// Cor GPUI a partir de 0xRRGGBB.
pub fn cor(c: u32) -> Hsla {
    rgb(c).into()
}

/// Liga o tema escuro e copia os tokens para o tema global.
pub fn aplicar(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let fonte = escolher_fonte(&cx.text_system().all_font_names());
    Theme::update(cx, |t| {
        t.font_family = fonte.into();
        t.font_size = px(TAM_CORPO);
        t.radius = px(RAIO);
        t.background = cor(FUNDO);
        t.foreground = cor(TEXTO);
        t.muted_foreground = cor(TEXTO_TERCIARIO);
        t.border = cor(CONTROLE_BORDA);
        t.group_box = cor(SUPERFICIE);
        t.popover = cor(SUPERFICIE);
        t.list_hover = cor(CONTROLE_HOVER);
        t.primary = cor(DESTAQUE);
        t.primary_hover = cor(DESTAQUE_HOVER);
        t.primary_active = cor(DESTAQUE_ATIVO);
        t.primary_foreground = cor(TEXTO_SOBRE_DESTAQUE);
        // O botão de destaque do gpui-component lê os campos próprios.
        t.button_primary = cor(DESTAQUE);
        t.button_primary_hover = cor(DESTAQUE_HOVER);
        t.button_primary_active = cor(DESTAQUE_ATIVO);
        t.button_primary_foreground = cor(TEXTO_SOBRE_DESTAQUE);
        // Botão padrão (variante `outline`): cinza com borda, como no Windows.
        t.secondary = cor(CONTROLE);
        t.secondary_hover = cor(CONTROLE_HOVER);
        t.secondary_active = cor(SELECIONADO);
        t.secondary_foreground = cor(TEXTO);
        t.input = cor(CONTROLE_BORDA);
        // Barra de rolagem sempre à vista quando o conteúdo passa da janela.
        t.scrollbar_mode = ScrollbarMode::Always;
        t.scrollbar = cor(FUNDO);
        t.scrollbar_thumb = cor(0x5A5B60);
        t.scrollbar_thumb_hover = cor(0x8A8B90);
        t.ring = cor(DESTAQUE);
        // Foco no Fluent: só a borda de 1 px tinge, sem anel por fora.
        t.focus_ring = false;
        t.switch_thumb = cor(TEXTO);
        t.link = cor(DESTAQUE);
        t.title_bar = cor(FUNDO);
        t.title_bar_border = cor(FUNDO);
    });
}

// ---------------------------------------------------------------------------
// Contraste (WCAG 2.x): conferido pelos testes só no texto principal
// ---------------------------------------------------------------------------

#[cfg(test)]
fn canal_linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
/// Luminância relativa de 0xRRGGBB.
pub fn luminancia(c: u32) -> f64 {
    let [_, r, g, b] = c.to_be_bytes();
    0.2126 * canal_linear(r) + 0.7152 * canal_linear(g) + 0.0722 * canal_linear(b)
}

#[cfg(test)]
/// Razão de contraste entre duas cores (1 a 21).
pub fn contraste(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminancia(a), luminancia(b));
    let (claro, escuro) = if la > lb { (la, lb) } else { (lb, la) };
    (claro + 0.05) / (escuro + 0.05)
}

#[cfg(test)]
mod testes {
    // Nomes explícitos: `super::*` traria o `#[test]` do GPUI.
    use super::{
        CONTROLE, DESTAQUE, DESTAQUE_ATIVO, DESTAQUE_HOVER, ESP_1, ESP_2, ESP_3, ESP_4, ESP_5,
        ESP_6, ESP_9, FONTE, FONTE_QUEDA, FUNDO, SUPERFICIE, SUPERFICIE_SUB, TAM_CORPO,
        TAM_LEGENDA, TAM_SUBTITULO, TEXTO, TEXTO_SECUNDARIO, TEXTO_SOBRE_DESTAQUE, contraste,
        escolher_fonte, luminancia,
    };

    #[test]
    fn destaque_e_o_ciano_do_logo() {
        assert_eq!(DESTAQUE, 0x38C8F0);
        let logo = include_str!("../../../../assets/logo.svg");
        assert!(logo.to_ascii_uppercase().contains("#38C8F0"));
    }

    #[test]
    fn tema_e_escuro() {
        for fundo in [FUNDO, SUPERFICIE, SUPERFICIE_SUB, CONTROLE] {
            assert!(luminancia(fundo) < 0.05, "{fundo:06X}");
        }
        assert!(luminancia(TEXTO) > luminancia(FUNDO));
    }

    #[test]
    fn texto_principal_legivel() {
        for fundo in [FUNDO, SUPERFICIE, SUPERFICIE_SUB, CONTROLE] {
            for texto in [TEXTO, TEXTO_SECUNDARIO] {
                let c = contraste(texto, fundo);
                assert!(c >= 4.5, "{texto:06X} sobre {fundo:06X}: {c:.2}");
            }
        }
        for d in [DESTAQUE, DESTAQUE_HOVER, DESTAQUE_ATIVO] {
            let c = contraste(TEXTO_SOBRE_DESTAQUE, d);
            assert!(c >= 4.5, "texto sobre {d:06X}: {c:.2}");
        }
    }

    #[test]
    fn contraste_de_referencia() {
        assert!((contraste(0x000000, 0xFFFFFF) - 21.).abs() < 1e-9);
        assert!((contraste(0x777777, 0x777777) - 1.).abs() < 1e-9);
    }

    #[test]
    fn fonte_variavel_com_queda() {
        assert_eq!(FONTE, "Segoe UI Variable");
        assert_eq!(escolher_fonte(&["Arial", "Segoe UI Variable"]), FONTE);
        assert_eq!(
            escolher_fonte(&["segoe ui variable text"]),
            "Segoe UI Variable Text"
        );
        assert_eq!(escolher_fonte(&["Arial", "Segoe UI"]), FONTE_QUEDA);
        assert_eq!(escolher_fonte::<&str>(&[]), FONTE_QUEDA);
    }

    #[test]
    fn escala_e_espacos() {
        let escala = [TAM_SUBTITULO, TAM_CORPO, TAM_LEGENDA];
        assert!(escala.windows(2).all(|p| p[0] > p[1]));
        let esp = [ESP_1, ESP_2, ESP_3, ESP_4, ESP_5, ESP_6, ESP_9];
        assert!(esp.iter().all(|e| e % 4. == 0.));
        assert!(esp.windows(2).all(|p| p[0] < p[1]));
    }
}

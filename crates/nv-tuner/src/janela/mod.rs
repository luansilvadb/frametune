//! Janela única: estado no topo, preferências, jogos e o Desfazer tudo.

mod tema;
mod textos;
mod trabalho;

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::{ActiveTheme, StyledExt, Theme, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use nv_tuner::app::Painel;
use nv_tuner::nucleo::Preferences;
use nvt_atualizacao::Manifesto;

use tema::EstadoBotao as _;
use textos::{self as t, Veredito};
use trabalho::{Comando, Evento};

/// Abre a janela (bloqueia até ela fechar).
pub fn abrir() {
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::component::set_locale("pt-BR");
        tema::aplicar(cx);
        let opcoes = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(tema::LARGURA_JANELA), px(tema::ALTURA_JANELA)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(t::TITULO_JANELA.into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(opcoes, cx, |_, cx| cx.new(Janela::new))
            .expect("falha ao abrir a janela");
    });
}

struct Janela {
    painel: Option<Painel>,
    /// Um comando em andamento (a thread executa um por vez).
    ocupado: bool,
    mensagem: Option<String>,
    atualizacao: Option<Manifesto>,
    confirmar_desfazer: bool,
    comandos: Sender<Comando>,
}

impl Janela {
    fn new(cx: &mut Context<Self>) -> Self {
        let (comandos, eventos) = trabalho::iniciar();
        Self::receber(eventos, cx);
        Self {
            painel: None,
            ocupado: true,
            mensagem: None,
            atualizacao: None,
            confirmar_desfazer: false,
            comandos,
        }
    }

    /// Consome os eventos da thread sem bloquear a janela.
    fn receber(eventos: Receiver<Evento>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let lote: Vec<Evento> = eventos.try_iter().collect();
                if lote.is_empty() {
                    continue;
                }
                let vivo = this.update(cx, |j, cx| {
                    for e in lote {
                        match e {
                            Evento::Painel(p) => j.painel = Some(*p),
                            Evento::Mensagem(m) => j.mensagem = Some(m),
                            Evento::Atualizacao(m) => j.atualizacao = Some(m),
                            Evento::Livre => j.ocupado = false,
                            Evento::Sair => cx.quit(),
                        }
                    }
                    cx.notify();
                });
                if vivo.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn enviar(&mut self, c: Comando, cx: &mut Context<Self>) {
        if self.ocupado {
            return;
        }
        self.ocupado = true;
        self.confirmar_desfazer = false;
        self.mensagem = None;
        let _ = self.comandos.send(c);
        cx.notify();
    }

    /// Troca uma preferência e aplica na hora.
    fn preferir(&mut self, mudar: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        let Some(p) = self.painel.as_mut() else {
            return;
        };
        if self.ocupado {
            return;
        }
        mudar(&mut p.preferencias);
        let prefs = p.preferencias.clone();
        self.enviar(Comando::Preferencias(prefs), cx);
    }
}

fn cartao(tema: &Theme) -> Div {
    v_flex()
        .w_full()
        .gap(px(tema::ESP_3))
        .p(px(tema::ESP_4))
        .rounded(px(tema::RAIO_CARTAO))
        .bg(tema.group_box)
}

fn rotulo(texto: impl Into<SharedString>, tema: &Theme) -> Div {
    div()
        .text_size(px(tema::TAM_LEGENDA))
        .font_medium()
        .text_color(tema.muted_foreground)
        .child(texto.into())
}

fn logo() -> Img {
    static LOGO: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    let imagem = LOGO.get_or_init(|| {
        std::sync::Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../../assets/png/nv-tuner-256.png").to_vec(),
        ))
    });
    img(imagem.clone()).size(px(tema::TAM_LOGO)).flex_shrink_0()
}

/// Grupo de botões exclusivos: o escolhido em destaque.
fn segmentado<T: Copy + PartialEq + 'static>(
    id: &'static str,
    opcoes: &[(T, &'static str)],
    atual: T,
    bloqueado: bool,
    aplicar: fn(&mut Preferences, T),
    cx: &mut Context<Janela>,
) -> Div {
    h_flex()
        .gap(px(tema::ESP_1))
        .flex_wrap()
        .children(opcoes.iter().enumerate().map(|(i, &(valor, rotulo))| {
            let botao = tema::botao((id, i))
                .h(px(tema::ALTURA_SEGMENTADO))
                .label(rotulo)
                .indisponivel(bloqueado)
                .on_click(cx.listener(move |j, _, _, cx| {
                    j.preferir(|p| aplicar(p, valor), cx);
                }));
            if valor == atual {
                botao.primary()
            } else {
                botao.ghost()
            }
        }))
}

impl Janela {
    fn topo(&self, tema: &Theme, cx: &mut Context<Self>) -> Div {
        let v = t::veredito(self.painel.as_ref());
        let cor = match v {
            Veredito::Otimizado => tema::cor(tema::VERDE),
            Veredito::Lendo => tema.muted_foreground,
            _ => tema::cor(tema::AMARELO),
        };
        let gpu = self.painel.as_ref().and_then(|p| p.gpu.clone());
        let ligado = self.painel.as_ref().is_some_and(|p| p.ligado);
        let pendente = matches!(v, Veredito::Pendente(_));
        let acoes = h_flex()
            .gap(px(tema::ESP_2))
            .when(pendente, |h| {
                h.child(
                    tema::botao("aplicar")
                        .primary()
                        .label(t::BOTAO_APLICAR)
                        .loading(self.ocupado)
                        .indisponivel(self.ocupado)
                        .on_click(cx.listener(|j, _, _, cx| j.enviar(Comando::Aplicar, cx))),
                )
            })
            .when(v == Veredito::Desligado, |h| {
                h.child(
                    tema::botao("religar")
                        .primary()
                        .label(t::BOTAO_RELIGAR)
                        .loading(self.ocupado)
                        .indisponivel(self.ocupado)
                        .on_click(cx.listener(|j, _, _, cx| j.enviar(Comando::Religar, cx))),
                )
            })
            .when(ligado && !self.confirmar_desfazer, |h| {
                h.child(
                    tema::botao("desfazer")
                        .outline()
                        .label(t::BOTAO_DESFAZER)
                        .indisponivel(self.ocupado)
                        .on_click(cx.listener(|j, _, _, cx| {
                            j.confirmar_desfazer = true;
                            cx.notify();
                        })),
                )
            });
        let confirmacao = self.confirmar_desfazer.then(|| {
            v_flex()
                .gap(px(tema::ESP_2))
                .child(div().child(t::CONFIRMAR_DESFAZER))
                .child(
                    h_flex()
                        .gap(px(tema::ESP_2))
                        .child(
                            tema::botao("confirmar-desfazer")
                                .danger()
                                .label(t::BOTAO_CONFIRMAR_DESFAZER)
                                .indisponivel(self.ocupado)
                                .on_click(
                                    cx.listener(|j, _, _, cx| j.enviar(Comando::Desfazer, cx)),
                                ),
                        )
                        .child(
                            tema::botao("cancelar-desfazer")
                                .ghost()
                                .label(t::BOTAO_CANCELAR)
                                .on_click(cx.listener(|j, _, _, cx| {
                                    j.confirmar_desfazer = false;
                                    cx.notify();
                                })),
                        ),
                )
        });
        cartao(tema)
            .child(
                h_flex().gap(px(tema::ESP_4)).child(logo()).child(
                    v_flex()
                        .flex_1()
                        .gap(px(tema::ESP_1))
                        .child(
                            div()
                                .text_size(px(tema::TAM_SUBTITULO))
                                .font_semibold()
                                .text_color(cor)
                                .child(v.titulo()),
                        )
                        .child(div().text_color(tema.muted_foreground).child(v.detalhe()))
                        .when_some(gpu, |d, g| d.child(rotulo(g, tema))),
                ),
            )
            .child(acoes)
            .children(confirmacao)
            .when_some(self.mensagem.clone(), |d, m| d.child(rotulo(m, tema)))
    }

    fn atualizacao(&self, tema: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let m = self.atualizacao.clone()?;
        Some(
            cartao(tema).child(
                h_flex()
                    .justify_between()
                    .gap(px(tema::ESP_4))
                    .child(div().child(format!(
                        "A versão {} do nv-tuner está disponível.",
                        m.versao
                    )))
                    .child(
                        tema::botao("atualizar")
                            .primary()
                            .label(t::BOTAO_ATUALIZAR)
                            .indisponivel(self.ocupado)
                            .on_click(cx.listener(move |j, _, _, cx| {
                                j.enviar(Comando::Atualizar(m.clone()), cx)
                            })),
                    ),
            ),
        )
    }

    fn preferencias(&self, tema: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.painel.as_ref()?.preferencias.clone();
        let bloqueado = self.ocupado || !self.painel.as_ref().is_some_and(|p| p.ligado);
        Some(
            cartao(tema)
                .child(rotulo(t::ROTULO_SINCRONISMO, tema))
                .child(segmentado(
                    "sincronismo",
                    &t::SINCRONISMO,
                    p.sincronismo,
                    bloqueado,
                    |p, v| p.sincronismo = v,
                    cx,
                ))
                .child(rotulo(t::ROTULO_PERFIL, tema))
                .child(segmentado(
                    "qualidade",
                    &t::QUALIDADE,
                    p.qualidade,
                    bloqueado,
                    |p, v| p.qualidade = v,
                    cx,
                ))
                .child(rotulo(t::ROTULO_LIMITE, tema))
                .child(segmentado(
                    "limite",
                    &t::LIMITES,
                    p.limite_fps,
                    bloqueado,
                    |p, v| p.limite_fps = v,
                    cx,
                )),
        )
    }

    fn jogos(&self, tema: &Theme) -> Option<Div> {
        let p = self.painel.as_ref()?;
        let lista = p.jogos.iter().map(|j| {
            v_flex()
                .gap(px(tema::ESP_1))
                .py(px(tema::ESP_2))
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().font_semibold().child(j.nome.clone()))
                        .child(rotulo(t::status_jogo(j.ajustes, j.pendentes), tema)),
                )
                .children(j.orientacoes.iter().map(|o| {
                    div()
                        .text_size(px(tema::TAM_LEGENDA))
                        .text_color(tema.muted_foreground)
                        .child(format!("• {}", t::orientacao(*o)))
                }))
        });
        Some(
            cartao(tema)
                .child(rotulo(t::ROTULO_JOGOS, tema))
                .when(p.jogos.is_empty(), |d| d.child(t::NENHUM_JOGO))
                .children(lista),
        )
    }
}

impl Render for Janela {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tema = cx.theme().clone();
        let conteudo = v_flex()
            .w_full()
            .max_w(px(tema::LARGURA_CONTEUDO))
            .gap(px(tema::ESP_4))
            .child(self.topo(&tema, cx))
            .children(self.atualizacao(&tema, cx))
            .children(self.preferencias(&tema, cx))
            .children(self.jogos(&tema));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(tema.background)
            .text_color(tema.foreground)
            .font_family(tema.font_family.clone())
            .text_size(px(tema::TAM_CORPO))
            .child(TitleBar::new().h(px(tema::ALTURA_BARRA)))
            .child(
                div()
                    .id("conteudo")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        h_flex()
                            .w_full()
                            .justify_center()
                            .px(px(tema::ESP_6))
                            .py(px(tema::ESP_6))
                            .child(conteudo),
                    ),
            )
    }
}

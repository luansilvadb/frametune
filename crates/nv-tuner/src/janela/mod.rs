//! Janela única no estilo Windows 11: status no topo, ajustes do driver,
//! jogos e o Desfazer tudo (com confirmação). Sob o status, só quando há o que
//! fazer na BIOS, uma linha de guia.
//!
//! A janela ajusta a altura ao conteúdo, sem espaço vazio no rodapé.

mod tema;
mod textos;
mod trabalho;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use nv_tuner::app::{JogoPainel, Painel};
use nv_tuner::motor::varredura::{FormatoIcone, formato_icone};
use nv_tuner::nucleo::Preferences;
use nvt_atualizacao::Manifesto;

use tema::cor;
use textos::{self as t, Mensagem, Tom, Veredito};
use trabalho::{Comando, Evento};

/// Título da janela, que `instancia` usa para achá-la.
pub use textos::TITULO_JANELA;

/// Logo da barra de título: o "n" simplificado (16 px lógicos), em 32 px
/// para ficar nítido até 200% de escala.
const LOGO: &[u8] = include_bytes!("../../../../assets/png/nv-tuner-pequeno-32.png");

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
            window_min_size: Some(size(px(tema::LARGURA_MINIMA), px(tema::ALTURA_MINIMA))),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(opcoes, cx, |window, cx| {
            cx.new(|cx| Janela::new(window, cx))
        })
        .expect("falha ao abrir a janela");
    });
}

struct Janela {
    painel: Option<Painel>,
    /// Um comando em andamento (a thread executa um por vez).
    ocupado: bool,
    mensagem: Option<Mensagem>,
    atualizacao: Option<Manifesto>,
    confirmar_desfazer: bool,
    /// Jogos com as dicas abertas (por nome). Todos começam fechados.
    abertos: HashSet<String>,
    comandos: Sender<Comando>,
    logo: Arc<Image>,
    /// Ícone oficial de cada jogo (por nome), montado quando chega um painel.
    icones: HashMap<String, Arc<Image>>,
    /// Última altura pedida à janela, para não repetir o pedido.
    altura_pedida: Rc<Cell<f32>>,
    /// Altura da parte fixa (tudo acima da lista de jogos), medida a cada
    /// quadro antes da lista, para o medidor somar as duas.
    altura_fixa: Rc<Cell<f32>>,
    /// Campo de busca da lista de jogos.
    busca: Entity<InputState>,
    _assinaturas: Vec<Subscription>,
}

impl Janela {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (comandos, eventos) = trabalho::iniciar();
        Self::receber(eventos, cx);
        let busca = cx.new(|cx| InputState::new(window, cx).placeholder(t::BUSCAR_JOGO));
        let assinatura = cx.subscribe_in(&busca, window, |_, _, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            busca,
            _assinaturas: vec![assinatura],
            painel: None,
            ocupado: true,
            mensagem: None,
            atualizacao: None,
            confirmar_desfazer: false,
            abertos: HashSet::new(),
            comandos,
            logo: Arc::new(Image::from_bytes(ImageFormat::Png, LOGO.to_vec())),
            icones: HashMap::new(),
            altura_pedida: Rc::new(Cell::new(0.)),
            altura_fixa: Rc::new(Cell::new(0.)),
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
                            Evento::Painel(p) => {
                                j.icones = icones_do_painel(&p);
                                j.painel = Some(*p);
                            }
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
        if self.ocupado || !p.ligado {
            return;
        }
        mudar(&mut p.preferencias);
        let prefs = p.preferencias.clone();
        self.enviar(Comando::Preferencias(prefs), cx);
    }
}

// ---------------------------------------------------------------------------
// Peças
// ---------------------------------------------------------------------------

fn icone(caminho: &'static str, tamanho: f32, c: u32) -> Icon {
    Icon::default()
        .path(caminho)
        .size(px(tamanho))
        .text_color(cor(c))
}

fn legenda(texto: impl Into<SharedString>, c: u32) -> Div {
    div()
        .text_size(px(tema::TAM_LEGENDA))
        .line_height(px(16.))
        .text_color(cor(c))
        .child(texto.into())
}

/// Cartão de um grupo (SettingsCard): canto de 4 px, borda escura.
fn cartao() -> Div {
    div()
        .bg(cor(tema::SUPERFICIE))
        .border_1()
        .border_color(cor(tema::BORDA_CARTAO))
        .rounded(px(tema::RAIO))
}

fn titulo_secao(texto: &'static str) -> Div {
    div()
        .font_semibold()
        .pb(px(tema::ESP_2))
        .pl(px(2.))
        .child(texto)
}

#[derive(Clone, Copy, PartialEq)]
enum Estilo {
    Destaque,
    Padrao,
}

/// Botão retangular do Fluent. Sem `ativo` ele fica apagado e não responde.
fn botao(
    id: impl Into<ElementId>,
    rotulo: &'static str,
    estilo: Estilo,
    ativo: bool,
) -> Stateful<Div> {
    let (fundo, hover, borda, texto) = match estilo {
        Estilo::Destaque => (
            tema::DESTAQUE,
            tema::DESTAQUE_HOVER,
            tema::DESTAQUE,
            tema::TEXTO_SOBRE_DESTAQUE,
        ),
        Estilo::Padrao => (
            tema::CONTROLE,
            tema::CONTROLE_HOVER,
            tema::CONTROLE_BORDA,
            tema::TEXTO,
        ),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(tema::ALTURA_BOTAO))
        .px(px(tema::ESP_4))
        .rounded(px(tema::RAIO))
        .border_1()
        .border_color(cor(borda))
        .bg(cor(fundo))
        .text_color(cor(texto))
        .when(estilo == Estilo::Destaque, |d| d.font_semibold())
        .child(rotulo)
        .map(|d| {
            if ativo {
                d.cursor_pointer().hover(move |s| s.bg(cor(hover)))
            } else {
                d.opacity(0.45)
            }
        })
}

/// Faixa de aviso (InfoBar).
fn faixa(tom: Tom, titulo: &str, texto: String) -> Div {
    let (icone_c, c, fundo) = match tom {
        Tom::Info => ("icons/info.svg", tema::DESTAQUE, tema::INFO_FUNDO),
        Tom::Sucesso => ("icons/circle-check.svg", tema::SUCESSO, tema::SUCESSO_FUNDO),
        Tom::Aviso => ("icons/triangle-alert.svg", tema::AVISO, tema::AVISO_FUNDO),
        Tom::Erro => ("icons/circle-x.svg", tema::ERRO, tema::ERRO_FUNDO),
    };
    h_flex()
        .gap(px(tema::ESP_3))
        .min_h(px(48.))
        .py(px(tema::ESP_2))
        .pl(px(tema::ESP_4))
        .pr(px(tema::ESP_2))
        .bg(cor(fundo))
        .border_1()
        .border_color(cor(tema::BORDA_CARTAO))
        .rounded(px(tema::RAIO))
        .child(icone(icone_c, 18., c))
        .child(
            h_flex()
                .flex_1()
                .flex_wrap()
                .gap(px(tema::ESP_2))
                .when(!titulo.is_empty(), |d| {
                    d.child(div().font_semibold().child(titulo.to_string()))
                })
                .child(div().text_color(cor(tema::TEXTO_SECUNDARIO)).child(texto)),
        )
}

/// Cores do status: (cor do ícone, fundo do círculo, ícone).
fn aparencia(v: &Veredito) -> (u32, u32, &'static str) {
    match v {
        Veredito::Lendo => (
            tema::DESTAQUE,
            tema::NEUTRO_SUAVE,
            "icons/loader-circle.svg",
        ),
        Veredito::SemDriver(_) => (tema::ERRO, tema::ERRO_SUAVE, "icons/circle-x.svg"),
        Veredito::Desligado => (
            tema::TEXTO_SECUNDARIO,
            tema::NEUTRO_SUAVE,
            "icons/power.svg",
        ),
        Veredito::JogoAberto(_) => (tema::AVISO, tema::AVISO_SUAVE, "icons/triangle-alert.svg"),
        Veredito::Pendente(_) => (tema::DESTAQUE, tema::DESTAQUE_SUAVE, "icons/refresh-cw.svg"),
        Veredito::Otimizado => (tema::SUCESSO, tema::SUCESSO_SUAVE, "icons/circle-check.svg"),
    }
}

// ---------------------------------------------------------------------------
// Seções
// ---------------------------------------------------------------------------

impl Janela {
    fn barra(&self) -> TitleBar {
        TitleBar::new().h(px(tema::ALTURA_BARRA)).child(
            h_flex()
                .gap(px(10.))
                .child(img(self.logo.clone()).size(px(16.)))
                .child(legenda(t::TITULO_JANELA, tema::TEXTO_SECUNDARIO))
                .child(legenda(t::versao_app(), tema::TEXTO_TERCIARIO).ml(px(-4.))),
        )
    }

    fn faixa_atualizacao(&self, cx: &mut Context<Self>) -> Option<Div> {
        let m = self.atualizacao.clone()?;
        let ativo = !self.ocupado;
        let texto = t::versao_disponivel(&m.versao.to_string());
        Some(faixa(Tom::Info, t::TITULO_ATUALIZACAO, texto).child(
            botao("atualizar", t::BOTAO_ATUALIZAR, Estilo::Padrao, ativo).when(ativo, |b| {
                b.on_click(
                    cx.listener(move |j, _, _, cx| j.enviar(Comando::Atualizar(m.clone()), cx)),
                )
            }),
        ))
    }

    fn status(&self, cx: &mut Context<Self>) -> Div {
        let v = t::veredito(self.painel.as_ref());
        let (c, fundo, caminho) = aparencia(&v);
        let ligado = self.painel.as_ref().is_some_and(|p| p.ligado);
        let sem_nvidia = self.painel.as_ref().is_some_and(|p| p.sem_nvidia);
        let livre = !self.ocupado;
        let gpu = self
            .painel
            .as_ref()
            .filter(|_| !matches!(v, Veredito::SemDriver(_)))
            .and_then(t::linha_gpu);
        let rotulo = |r: &'static str| if self.ocupado { t::BOTAO_OCUPADO } else { r };

        let texto = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(tema::ESP_1))
            .child(
                div()
                    .text_size(px(tema::TAM_SUBTITULO))
                    .line_height(px(28.))
                    .font_semibold()
                    .child(v.titulo()),
            )
            .map(|d| {
                let detalhe = v.detalhe(sem_nvidia);
                if detalhe.is_empty() {
                    d
                } else {
                    d.child(div().text_color(cor(tema::TEXTO_SECUNDARIO)).child(detalhe))
                }
            })
            .map(|d| match &v {
                Veredito::JogoAberto(processos) => {
                    d.child(h_flex().flex_wrap().gap(px(6.)).mt(px(6.)).children(
                        processos.iter().map(|p| {
                            div()
                                .font_family(tema::FONTE_MONO)
                                .text_size(px(tema::TAM_LEGENDA))
                                .line_height(px(16.))
                                .px(px(tema::ESP_2))
                                .py(px(3.))
                                .rounded(px(tema::RAIO))
                                .bg(cor(tema::CONTROLE))
                                .text_color(cor(0xE4E4E7))
                                .child(p.clone())
                        }),
                    ))
                }
                Veredito::SemDriver(e) => {
                    d.child(legenda(t::detalhe_erro(e), tema::TEXTO_TERCIARIO).mt(px(tema::ESP_1)))
                }
                _ => d,
            })
            .when_some(gpu, |d, g| {
                d.child(
                    h_flex()
                        .gap(px(6.))
                        .mt(px(tema::ESP_1))
                        .child(icone("icons/cpu.svg", 14., tema::TEXTO_TERCIARIO))
                        .child(legenda(g, tema::TEXTO_TERCIARIO)),
                )
            });

        let acoes = h_flex()
            .gap(px(tema::ESP_2))
            .flex_shrink_0()
            .when(matches!(v, Veredito::Pendente(_)), |h| {
                h.child(
                    botao("aplicar", rotulo(t::BOTAO_APLICAR), Estilo::Destaque, livre)
                        .when(livre, |b| {
                            b.on_click(cx.listener(|j, _, _, cx| j.enviar(Comando::Aplicar, cx)))
                        }),
                )
            })
            .when(v == Veredito::Desligado, |h| {
                h.child(
                    botao("religar", rotulo(t::BOTAO_RELIGAR), Estilo::Destaque, livre)
                        .when(livre, |b| {
                            b.on_click(cx.listener(|j, _, _, cx| j.enviar(Comando::Religar, cx)))
                        }),
                )
            })
            .when(ligado, |h| {
                h.child(
                    botao("desfazer", t::BOTAO_DESFAZER, Estilo::Padrao, livre).when(livre, |b| {
                        b.on_click(cx.listener(|j, _, _, cx| {
                            j.confirmar_desfazer = true;
                            cx.notify();
                        }))
                    }),
                )
            });

        let cartao_status = h_flex()
            .gap(px(tema::ESP_5))
            .p(px(tema::ESP_5))
            .bg(cor(tema::SUPERFICIE))
            .border_1()
            .border_color(cor(tema::BORDA_CARTAO))
            .rounded(px(tema::RAIO_GRANDE))
            .child(
                div()
                    .size(px(56.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(cor(fundo))
                    .map(|d| {
                        let icone = icone(caminho, 28., c);
                        if v == Veredito::Lendo {
                            // Anel de progresso: gira sem parar, em velocidade constante.
                            d.child(icone.with_animation(
                                "anel",
                                Animation::new(Duration::from_millis(900)).repeat(),
                                |i, delta| i.transform(Transformation::rotate(percentage(delta))),
                            ))
                        } else {
                            d.child(icone)
                        }
                    }),
            )
            .child(texto)
            .child(acoes);

        // A recusa por jogo aberto já está no status: não repete a faixa.
        let mensagem = self
            .mensagem
            .clone()
            .filter(|_| !matches!(v, Veredito::JogoAberto(_)));
        v_flex()
            .gap(px(tema::ESP_3))
            .child(cartao_status)
            .when_some(mensagem, |d, m| {
                d.child(
                    faixa(m.tom, m.titulo, m.texto).child(
                        div()
                            .id("fechar-mensagem")
                            .size(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(tema::RAIO))
                            .cursor_pointer()
                            .hover(|s| s.bg(cor(tema::CONTROLE_HOVER)))
                            .child(icone("icons/x.svg", 14., tema::TEXTO_SECUNDARIO))
                            .on_click(cx.listener(|j, _, _, cx| {
                                j.mensagem = None;
                                cx.notify();
                            })),
                    ),
                )
            })
            .children(self.guia_bios())
    }

    /// Linha discreta de guia da BIOS: o que o app não pode aplicar. Sem
    /// botão, e não muda o status acima.
    fn guia_bios(&self) -> Option<Div> {
        let x = self.painel.as_ref()?.xmp?;
        Some(
            h_flex()
                .items_start()
                .gap(px(tema::ESP_2))
                .px(px(2.))
                .child(icone("icons/memory-stick.svg", 14., tema::TEXTO_TERCIARIO))
                .child(
                    legenda(x.aviso(), tema::TEXTO_SECUNDARIO)
                        .flex_1()
                        .min_w_0(),
                ),
        )
    }

    /// Esqueleto enquanto o painel não chega.
    fn esqueleto(&self) -> Option<impl IntoElement> {
        if self.painel.is_some() {
            return None;
        }
        let barra = |w: f32| {
            div()
                .w(px(w))
                .h(px(14.))
                .rounded(px(tema::RAIO))
                .bg(cor(tema::ESQUELETO))
        };
        let bloco = |h: f32| cartao().h(px(h));
        Some(
            v_flex()
                .gap(px(tema::VAO_GRUPO))
                .child(barra(120.).mb(px(tema::ESP_2)))
                .child(bloco(68.))
                .child(barra(80.).mt(px(tema::ESP_6)).mb(px(tema::ESP_2)))
                .child(bloco(tema::ALTURA_LINHA))
                .child(bloco(tema::ALTURA_LINHA))
                // Pulsa como o Skeleton do gpui-component: some até a metade e volta.
                .with_animation(
                    "esqueleto",
                    Animation::new(Duration::from_millis(1600))
                        .repeat()
                        .with_easing(bounce(ease_in_out)),
                    |d, delta| d.opacity(1. - delta * 0.5),
                ),
        )
    }

    fn seletor_limite(&self, p: &Painel, cx: &mut Context<Self>) -> Div {
        let atual = p.preferencias.limite_fps;
        let ativo = p.ligado;
        h_flex()
            .p(px(2.))
            .gap(px(2.))
            .flex_shrink_0()
            .rounded(px(6.))
            .bg(cor(tema::FUNDO))
            .border_1()
            .border_color(cor(tema::TRILHO_BORDA))
            .children(t::LIMITES.iter().enumerate().map(|(i, &(valor, rotulo))| {
                let marcado = valor == atual;
                div()
                    .id(("limite", i))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(tema::ALTURA_SEGMENTO))
                    .min_w(px(44.))
                    .px(px(10.))
                    .rounded(px(tema::RAIO))
                    .border_1()
                    .map(|d| {
                        if marcado {
                            d.bg(cor(tema::SELECIONADO))
                                .border_color(cor(tema::SELECIONADO_BORDA))
                                .font_semibold()
                        } else {
                            d.border_color(transparent_black())
                                .text_color(cor(tema::TEXTO_SECUNDARIO))
                        }
                    })
                    .child(rotulo)
                    .when(ativo && !marcado, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(cor(tema::CONTROLE_HOVER)))
                            .on_click(cx.listener(move |j, _, _, cx| {
                                j.preferir(|p| p.limite_fps = valor, cx);
                            }))
                    })
            }))
    }

    fn ajustes(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.painel.as_ref()?;
        // São do driver o limite de FPS e, pela NVAPI, a tela.
        if p.erro_driver.is_some() || p.sem_nvidia {
            return None;
        }
        let limite = cartao()
            .flex()
            .items_center()
            .gap(px(tema::ESP_4))
            .min_h(px(68.))
            .px(px(tema::ESP_4))
            .py(px(tema::ESP_3))
            .when(!p.ligado, |d| d.opacity(0.45))
            .child(icone("icons/gauge.svg", 20., tema::TEXTO))
            .child(
                v_flex()
                    .flex_1()
                    .child(t::ROTULO_LIMITE)
                    .child(legenda(t::DESCRICAO_LIMITE, tema::TEXTO_TERCIARIO)),
            )
            .child(self.seletor_limite(p, cx));

        let tela = (!p.tela.is_empty()).then(|| {
            cartao()
                .flex()
                .gap(px(tema::ESP_4))
                .px(px(tema::ESP_4))
                .py(px(14.))
                .child(
                    div()
                        .mt(px(2.))
                        .child(icone("icons/monitor.svg", 20., tema::TEXTO)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .gap(px(6.))
                        .child(
                            v_flex()
                                .child(t::ROTULO_TELA)
                                .child(legenda(t::AVISO_TELA, tema::TEXTO_TERCIARIO)),
                        )
                        .children(p.tela.iter().map(|a| {
                            h_flex()
                                .gap(px(tema::ESP_2))
                                .text_color(cor(tema::TEXTO_SECUNDARIO))
                                .child(div().size(px(4.)).rounded_full().bg(cor(tema::DESTAQUE)))
                                .child(t::ajuste_tela(a))
                        })),
                )
                .child(
                    legenda(t::tela_pendente(p.tela.len()), tema::DESTAQUE)
                        .self_center()
                        .flex_shrink_0(),
                )
        });

        Some(
            v_flex()
                .gap(px(tema::VAO_GRUPO))
                .child(titulo_secao(t::SECAO_AJUSTES))
                .child(limite)
                .children(tela),
        )
    }

    /// Ícone oficial do jogo; sem ele, a sigla no quadrado.
    fn icone_jogo(&self, j: &JogoPainel) -> Div {
        let caixa = div()
            .size(px(32.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center();
        match self.icones.get(&j.nome) {
            Some(icone) => caixa.child(
                img(icone.clone())
                    .size(px(32.))
                    .rounded(px(6.))
                    .object_fit(ObjectFit::Contain),
            ),
            None => caixa
                .rounded(px(6.))
                .bg(cor(tema::SELECIONADO))
                .text_size(px(tema::TAM_LEGENDA))
                .font_semibold()
                .text_color(cor(0xE4E4E7))
                .child(t::sigla(&j.nome)),
        }
    }

    fn linha_jogo(&self, i: usize, j: &JogoPainel, cx: &mut Context<Self>) -> Div {
        let tem_dicas = !j.orientacoes.is_empty();
        let aberto = tem_dicas && self.abertos.contains(&j.nome);
        let globais = self.painel.as_ref().map_or(0, |p| p.pendentes_globais);
        let (status, ok) = t::status_jogo(j.ajustes, j.pendentes, globais);
        let status_c = if ok { tema::SUCESSO } else { tema::DESTAQUE };
        let nome = j.nome.clone();
        let linha = div()
            .id(("jogo", i))
            .flex()
            .items_center()
            .gap(px(tema::ESP_4))
            .min_h(px(tema::ALTURA_LINHA))
            .px(px(tema::ESP_4))
            .py(px(tema::ESP_3))
            .child(self.icone_jogo(j))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(j.nome.clone())
                    .child(legenda(
                        t::dicas_jogo(j.orientacoes.len()),
                        tema::TEXTO_TERCIARIO,
                    )),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .text_size(px(tema::TAM_LEGENDA))
                    .text_color(cor(status_c))
                    .when(ok, |d| d.child(icone("icons/check.svg", 14., status_c)))
                    .child(status),
            )
            .child(
                div()
                    .w(px(20.))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .when(tem_dicas, |d| {
                        let seta = if aberto {
                            "icons/chevron-up.svg"
                        } else {
                            "icons/chevron-down.svg"
                        };
                        d.child(icone(seta, 14., tema::TEXTO_SECUNDARIO))
                    }),
            )
            .when(tem_dicas, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(cor(tema::CONTROLE_HOVER)))
                    .on_click(cx.listener(move |jan, _, _, cx| {
                        if !jan.abertos.remove(&nome) {
                            jan.abertos.insert(nome.clone());
                        }
                        cx.notify();
                    }))
            });

        let dicas = aberto.then(|| {
            v_flex()
                .gap(px(tema::ESP_2))
                .pt(px(tema::ESP_3))
                .pb(px(14.))
                .pr(px(tema::ESP_4))
                .pl(px(64.))
                .border_t_1()
                .border_color(cor(tema::BORDA_CARTAO))
                .bg(cor(tema::SUPERFICIE_SUB))
                .child(legenda(t::FACA_NO_JOGO, tema::TEXTO_TERCIARIO))
                .children(j.orientacoes.iter().enumerate().map(|(k, o)| {
                    h_flex()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            div()
                                .size(px(18.))
                                .mt(px(1.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .border_color(cor(0x5A5B60))
                                .text_size(px(11.))
                                .text_color(cor(tema::TEXTO_SECUNDARIO))
                                .child((k + 1).to_string()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_color(cor(0xDCDCE0))
                                .child(t::orientacao(*o)),
                        )
                }))
        });

        cartao().overflow_hidden().child(linha).children(dicas)
    }

    /// Seção de jogos em duas partes: o cabeçalho (rótulo, contagem e busca),
    /// que fica parado, e a lista, a única parte da janela que rola.
    fn jogos(&self, cx: &mut Context<Self>) -> Option<(Div, Div)> {
        let p = self.painel.as_ref()?;
        if p.erro_driver.is_some() {
            return None;
        }
        let vazio = p.jogos.is_empty().then(|| {
            cartao()
                .flex()
                .items_center()
                .gap(px(tema::ESP_4))
                .min_h(px(tema::ALTURA_LINHA))
                .px(px(tema::ESP_4))
                .py(px(tema::ESP_3))
                .child(icone("icons/gamepad-2.svg", 20., tema::TEXTO_TERCIARIO))
                .child(v_flex().child(t::NENHUM_JOGO).child(legenda(
                    if p.sem_nvidia {
                        t::NENHUM_JOGO_DETALHE_SEM_NVIDIA
                    } else {
                        t::NENHUM_JOGO_DETALHE
                    },
                    tema::TEXTO_TERCIARIO,
                )))
        });
        let busca = self.busca.read(cx).value().to_string();
        let linhas: Vec<Div> = p
            .jogos
            .iter()
            .enumerate()
            .filter(|(_, j)| t::combina(&j.nome, &busca))
            .map(|(i, j)| self.linha_jogo(i, j, cx))
            .collect();
        let achados = linhas.len();
        let sem_resultado = (!p.jogos.is_empty() && achados == 0).then(|| {
            cartao()
                .flex()
                .items_center()
                .gap(px(tema::ESP_4))
                .min_h(px(tema::ALTURA_LINHA))
                .px(px(tema::ESP_4))
                .py(px(tema::ESP_3))
                .child(icone("icons/search.svg", 20., tema::TEXTO_TERCIARIO))
                .child(t::sem_resultado(busca.trim()))
        });
        let campo = (!p.jogos.is_empty()).then(|| {
            div().flex_1().min_w(px(160.)).child(
                Input::new(&self.busca)
                    .prefix(icone("icons/search.svg", 14., tema::TEXTO_TERCIARIO))
                    .cleanable(true)
                    .h(px(tema::ALTURA_BOTAO))
                    .bg(cor(tema::CONTROLE))
                    .border_color(cor(tema::CONTROLE_BORDA))
                    .rounded(px(tema::RAIO)),
            )
        });
        let cabecalho = h_flex()
            .items_center()
            .gap(px(tema::ESP_4))
            .pb(px(tema::ESP_2))
            .pl(px(2.))
            .child(
                h_flex()
                    .items_baseline()
                    .gap(px(tema::ESP_2))
                    .flex_shrink_0()
                    .child(div().font_semibold().child(t::ROTULO_JOGOS))
                    .child(legenda(
                        t::contagem_jogos(p.jogos.len(), achados, !busca.trim().is_empty()),
                        tema::TEXTO_TERCIARIO,
                    )),
            )
            .children(campo);
        let lista = v_flex()
            .gap(px(tema::VAO_GRUPO))
            .children(vazio)
            .children(sem_resultado)
            .children(linhas);
        Some((cabecalho, lista))
    }

    /// Caixa de diálogo do Desfazer tudo, sobre um véu.
    fn dialogo(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !self.confirmar_desfazer {
            return None;
        }
        let livre = !self.ocupado;
        let aviso = if self.painel.as_ref().is_some_and(|p| p.sem_nvidia) {
            t::CONFIRMAR_DESFAZER_SEM_NVIDIA
        } else {
            t::CONFIRMAR_DESFAZER
        };
        Some(
            div()
                .id("veu")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(cor(tema::VEU).opacity(tema::VEU_ALFA))
                .child(
                    v_flex()
                        .w(px(448.))
                        .bg(cor(0x2B2C30))
                        .border_1()
                        .border_color(cor(tema::CONTROLE_BORDA))
                        .rounded(px(tema::RAIO_GRANDE))
                        .overflow_hidden()
                        .shadow_lg()
                        .child(
                            v_flex()
                                .gap(px(tema::ESP_3))
                                .p(px(tema::ESP_6))
                                .child(
                                    div()
                                        .text_size(px(tema::TAM_SUBTITULO))
                                        .line_height(px(28.))
                                        .font_semibold()
                                        .child(t::TITULO_CONFIRMAR),
                                )
                                .child(div().text_color(cor(tema::TEXTO_SECUNDARIO)).child(aviso)),
                        )
                        .child(
                            h_flex()
                                .gap(px(tema::ESP_2))
                                .p(px(tema::ESP_6))
                                .bg(cor(0x202124))
                                .border_t_1()
                                .border_color(cor(tema::BORDA_CARTAO))
                                .child(
                                    botao(
                                        "confirmar-desfazer",
                                        t::BOTAO_CONFIRMAR_DESFAZER,
                                        Estilo::Destaque,
                                        livre,
                                    )
                                    .flex_1()
                                    .when(livre, |b| {
                                        b.on_click(cx.listener(|j, _, _, cx| {
                                            j.enviar(Comando::Desfazer, cx)
                                        }))
                                    }),
                                )
                                .child(
                                    botao(
                                        "cancelar-desfazer",
                                        t::BOTAO_CANCELAR,
                                        Estilo::Padrao,
                                        true,
                                    )
                                    .flex_1()
                                    .on_click(cx.listener(
                                        |j, _, _, cx| {
                                            j.confirmar_desfazer = false;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                ),
        )
    }

    /// Mede o conteúdo e ajusta a altura da janela a ele (no próximo
    /// quadro), sem passar da borda de baixo da tela.
    /// Mede a parte fixa e guarda a altura para o `medidor`.
    fn medidor_fixo(&self) -> impl IntoElement {
        let fixa = self.altura_fixa.clone();
        canvas(
            move |limites, _, _| fixa.set(f32::from(limites.size.height)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Ajusta a altura da janela ao conteúdo: parte fixa + lista inteira.
    /// Fica dentro do conteúdo da lista, que tem a altura natural dela, não
    /// a da área visível.
    fn medidor(&self, buscando: bool) -> impl IntoElement {
        let pedida = self.altura_pedida.clone();
        let fixa = self.altura_fixa.clone();
        // Durante a busca a altura fica parada: a janela não encolhe a cada letra.
        let pronto = self.painel.is_some() && !buscando;
        canvas(
            move |limites, window, cx| {
                if !pronto || window.is_maximized() || window.is_fullscreen() {
                    return;
                }
                let mut alvo = fixa.get() + f32::from(limites.size.height) + tema::ALTURA_BARRA;
                if let Some(tela) = window.display(cx) {
                    let t = tela.bounds();
                    let topo = f32::from(window.bounds().origin.y - t.origin.y);
                    let livre = f32::from(t.size.height) - topo - 48.;
                    alvo = alvo.min(livre);
                }
                let alvo = alvo.max(tema::ALTURA_MINIMA).round();
                if (alvo - pedida.get()).abs() < 1. {
                    return;
                }
                pedida.set(alvo);
                window.on_next_frame(move |window, _| {
                    let largura = window.viewport_size().width;
                    window.resize(size(largura, px(alvo)));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl Render for Janela {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tema_global = cx.theme().clone();
        let buscando = !self.busca.read(cx).value().trim().is_empty();
        let (cabecalho, lista) = self.jogos(cx).unzip();
        // Parte fixa: nunca rola. Quando há lista, o vão até ela é o de um
        // grupo, como entre o cabeçalho e os cartões.
        let fixa = v_flex()
            .relative()
            .w_full()
            .flex_shrink_0()
            .gap(px(tema::ESP_6))
            .px(px(tema::ESP_9))
            .pt(px(tema::ESP_4))
            .when(lista.is_some(), |d| d.pb(px(tema::VAO_GRUPO)))
            .children(self.faixa_atualizacao(cx))
            .child(self.status(cx))
            .children(self.esqueleto())
            .children(self.ajustes(cx))
            .children(cabecalho)
            .child(self.medidor_fixo());
        let jogos = div()
            .relative()
            .w_full()
            .px(px(tema::ESP_9))
            .pb(px(tema::ESP_6 + tema::ESP_2))
            .children(lista)
            .child(self.medidor(buscando));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // Clicar fora do campo de busca tira o foco dele. Na fase de
            // captura, antes do campo: um clique nele o foca de novo.
            .capture_any_mouse_down(|_, window, cx| window.blur(cx))
            .on_key_down(|e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    window.blur(cx);
                }
            })
            .bg(cor(tema::FUNDO))
            .text_color(cor(tema::TEXTO))
            .font_family(tema_global.font_family.clone())
            .text_size(px(tema::TAM_CORPO))
            .line_height(px(20.))
            .child(self.barra())
            .child(fixa)
            .child(
                div()
                    .id("jogos")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(jogos),
            )
            .children(self.dialogo(cx))
    }
}

/// Imagens dos ícones do painel. O decodificador do `.ico` pega a maior
/// imagem do arquivo e a GPU reduz para 32 px.
fn icones_do_painel(p: &Painel) -> HashMap<String, Arc<Image>> {
    p.jogos
        .iter()
        .filter_map(|j| {
            let bytes = j.icone.clone()?;
            let formato = match formato_icone(&bytes)? {
                FormatoIcone::Ico => ImageFormat::Ico,
                FormatoIcone::Jpeg => ImageFormat::Jpeg,
                FormatoIcone::Png => ImageFormat::Png,
            };
            Some((j.nome.clone(), Arc::new(Image::from_bytes(formato, bytes))))
        })
        .collect()
}

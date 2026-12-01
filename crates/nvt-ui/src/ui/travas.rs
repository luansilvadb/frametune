//! Travas do registro (`regras/funcionalidades.toml`) na interface: todo
//! controle da tela está no registro, todo caminho de ativação existe, e o
//! alcance do interruptor, do Desfazer, do Reverter e de "Aplicar melhorias" é o
//! declarado.

use core::prelude::v1::test;
use std::collections::{BTreeMap, BTreeSet};

use nvt_ipc::{
    AcaoAdiada, Adiamento, Camada, Estado, EstadoExperimental, FalhaRestauracao, ImpactoVisual,
    MotivoPausa, Mudanca, Plano, PlanoPerfil, Resposta, RestauracaoPendente, StatusMudanca,
};

use super::inicio::{BotaoAplicar, Oferta, acao_do_interruptor, oferta};
use crate::arquivo_jogo::reverter;
use crate::demonstracao::{self, Cenario};
use crate::modelo::{Comando, Conexao, EstadoUi, Evento, Fatos, veredito};
use crate::servico::{AcaoInicio, dados_das_respostas, saude_da_resposta};

#[path = "../../../nvt-core/tests/varredura/mod.rs"]
mod varredura;
use varredura::{Fonte, chaves, falhar, posicoes, producao, registro};

const O_QUE_FAZER: &str = "O que fazer: acerte `ativacao` e as chaves controle: da entrada em \
    regras/funcionalidades.toml (controle novo precisa de uma). Ver CONTRIBUTING.md, \"Registro \
    do que o app faz\".";

// ---------------------------------------------------------------------------
// Controles
// ---------------------------------------------------------------------------

/// O que cria um controle: o ID vem logo depois.
const CRIADORES: &[&str] = &[
    "botao(",
    "botao_base(",
    "botao_compacto(",
    "botao_icone(",
    "botao_abrir(",
    "passo(",
    "segmentado(",
    "Switch::new(",
    "Button::new(",
    "Checkbox::new(",
    "Slider::new(",
    "Input::new(",
    ".id(",
];

/// Controles sem ID literal: (arquivo, depois do criador, chave).
const SEM_LITERAL: &[(&str, &str, &str)] = &[
    (
        "crates/nvt-ui/src/ui/estrutura/lateral.rs",
        ".id(secao.chave",
        "menu",
    ),
    (
        "crates/nvt-ui/src/ui/jogos.rs",
        "Input::new(&busca",
        "busca-jogos",
    ),
];

/// Peças que recebem o ID de quem as usa (o uso é que conta).
const PECAS: &[(&str, &str)] = &[
    ("crates/nvt-ui/src/tema.rs", "Button::new(id"),
    ("crates/nvt-ui/src/tema.rs", "botao_base(id"),
    ("crates/nvt-ui/src/ui/inicio.rs", "botao_base(id"),
    (
        "crates/nvt-ui/src/ui/jogos/preferencias.rs",
        "botao_compacto(id",
    ),
    // `textos::jogos::passo`, que só numera um texto.
    ("crates/nvt-ui/src/ui/jogos.rs", "passo(i + 1"),
    ("crates/nvt-ui/src/ui/jogos/segmentado.rs", ".id((id"),
    ("crates/nvt-ui/src/ui/movimento.rs", ".id(id"),
];

/// IDs dos controles de um arquivo e o que não deu para entender nele.
///
/// Um criador de botão é sempre controle; um `.id(..)` só se o próximo `on_click`
/// vem antes de outro criador.
fn controles(f: &Fonte) -> (BTreeSet<String>, Vec<String>) {
    let mut achados = BTreeSet::new();
    let mut erros = Vec::new();
    // Aspas até cada posição: a string do ID é a de número `aspas / 2`.
    let aspas = |i: usize| f.codigo[..i].matches('"').count();
    let mut criados: Vec<(usize, &str)> = CRIADORES
        .iter()
        .flat_map(|c| {
            posicoes(&f.codigo, c)
                .into_iter()
                .filter(|i| !f.codigo[..*i].ends_with("fn "))
                .map(move |i| (i, *c))
        })
        .collect();
    criados.sort();
    let cliques = posicoes(&f.codigo, ".on_click(");
    if let (Some(clique), primeiro) = (cliques.first(), criados.first())
        && primeiro.is_none_or(|(i, _)| clique < i)
    {
        erros.push(format!("{}: on_click sem ID antes", f.arquivo));
    }
    for (n, (i, criador)) in criados.iter().enumerate() {
        let fim = criados.get(n + 1).map_or(f.codigo.len(), |(j, _)| *j);
        let trecho = &f.codigo[*i..fim];
        let n_cliques = cliques.iter().filter(|c| (*i..fim).contains(c)).count();
        if n_cliques > 1 {
            erros.push(format!(
                "{}: {n_cliques} on_click depois de um só ID: {}",
                f.arquivo,
                trecho.chars().take(60).collect::<String>()
            ));
        }
        let depois = trecho[criador.len()..].trim_start_matches(['(', ' ']);
        if *criador == ".id(" && n_cliques == 0 {
            continue;
        }
        let nome = match SEM_LITERAL
            .iter()
            .find(|(a, t, _)| *a == f.arquivo && trecho.starts_with(t))
        {
            Some((_, _, chave)) => (*chave).to_owned(),
            None if depois.starts_with('"') => f.literais[aspas(*i) / 2].clone(),
            None if PECAS
                .iter()
                .any(|(a, t)| *a == f.arquivo && trecho.starts_with(t)) =>
            {
                continue;
            }
            None => {
                erros.push(format!(
                    "{}: controle sem ID literal (dê um, ou ponha em SEM_LITERAL): {}",
                    f.arquivo,
                    trecho.chars().take(60).collect::<String>()
                ));
                continue;
            }
        };
        achados.insert(nome);
    }
    if f.codigo.contains("TitleBar::new(") {
        achados.insert("barra-de-titulo".into());
    }
    (achados, erros)
}

fn da_interface() -> Vec<Fonte> {
    producao()
        .into_iter()
        .filter(|f| f.arquivo.starts_with("crates/nvt-ui/src/"))
        .collect()
}

#[test]
fn todo_controle_da_tela_esta_no_registro_e_vice_versa() {
    let mut achados = BTreeSet::new();
    let mut erros = Vec::new();
    for f in da_interface() {
        let (a, e) = controles(&f);
        achados.extend(a);
        erros.extend(e);
    }
    let registrados = chaves("controle");
    erros.extend(
        achados
            .difference(&registrados)
            .map(|c| format!("o controle {c} existe na tela e nenhuma entrada o cobre")),
    );
    erros.extend(
        registrados
            .difference(&achados)
            .map(|c| format!("controle:{c} está no registro e não existe na nvt-ui")),
    );
    falhar(&erros, O_QUE_FAZER);
}

#[test]
fn clique_e_preferencia_apontam_um_controle() {
    let erros: Vec<String> = registro()
        .iter()
        .filter(|f| matches!(f.ativacao.as_str(), "clique" | "preferencia"))
        .filter(|f| f.chaves("controle").next().is_none())
        .map(|f| format!("{}: ativação {} sem controle:", f.id, f.ativacao))
        .collect();
    falhar(&erros, O_QUE_FAZER);
}

#[test]
fn o_leitor_de_controles_acha_o_que_deve() {
    let ids = |s: &str| controles(&Fonte::de(s)).0.into_iter().collect::<Vec<_>>();
    let erros = |s: &str| controles(&Fonte::de(s)).1.len();
    assert_eq!(
        ids("tema::botao(\n  \"a\",\n).on_click(f); Switch::new(\"b\")"),
        ["a", "b"]
    );
    assert_eq!(
        ids("tema::botao_compacto((\"c\", i)).label(\"texto\")"),
        ["c"]
    );
    assert_eq!(ids("div().id(\"d\").on_click(f)"), ["d"]);
    assert!(ids("div().id(\"e\").child(x)").is_empty());
    assert!(ids("// tema::botao(\"f\")\nlet s = \"botao(\";").is_empty());
    assert_eq!(erros("tema::botao(x).on_click(f)"), 1);
    assert_eq!(erros("div().on_click(f)"), 1);
    assert_eq!(
        erros("tema::botao(\"g\").on_click(f); div().on_click(g)"),
        1
    );
}

// ---------------------------------------------------------------------------
// Alcance
// ---------------------------------------------------------------------------

/// Uma lista só para os valores e para o `match`: variante nova não compila até
/// entrar na enumeração.
macro_rules! todas {
    ($tipo:ident: $($v:ident)+) => {{
        fn _exaustivo(x: $tipo) {
            match x {
                $($tipo::$v => {})+
            }
        }
        [$($tipo::$v),+]
    }};
}

const FALHA: fn() -> FalhaRestauracao = || FalhaRestauracao {
    desfeitos: 1,
    falhas: 2,
    motivo: "x".into(),
    tentativas: 1,
    esgotada: false,
    quando_unix: 1,
};

fn estado_base() -> Estado {
    demonstracao::dados(Cenario::Otimizado)
        .estado
        .expect("o cenário tem estado")
}

/// Estados que o protocolo pode trazer, no que decide a oferta.
fn estados() -> Vec<Resposta> {
    let mut v = vec![Resposta::erro(nvt_ipc::CodigoErro::Interno, "x")];
    let motivos = todas!(MotivoPausa: Desfazer ResetExterno EstadoPerdido);
    let pausas = [(false, None), (true, None)]
        .into_iter()
        .chain(motivos.map(|m| (true, Some(m))));
    let acoes = todas!(AcaoAdiada: AplicarPlano TratarDeriva RestaurarOriginal);
    for (pausada, motivo) in pausas {
        for acao in [None].into_iter().chain(acoes.map(Some)) {
            for restauracao in [None, Some(None), Some(Some(FALHA()))] {
                for (gpu, presente, pendente) in [
                    (true, true, false),
                    (true, true, true),
                    (true, false, false),
                    (false, true, false),
                ] {
                    let mut e = estado_base();
                    e.autonomia_pausada = pausada;
                    e.motivo_pausa = motivo;
                    e.adiamento = acao.map(|acao| Adiamento {
                        processos: vec!["cs2.exe".into()],
                        desde_unix: 1,
                        acao,
                        lista_indisponivel: false,
                    });
                    e.restauracao = restauracao.clone().map(|falha| RestauracaoPendente {
                        desde_unix: 1,
                        falha,
                    });
                    e.agente.presente = presente;
                    e.agente.restauracao_pendente = pendente;
                    if !gpu {
                        e.gpu = None;
                    }
                    v.push(Resposta::Estado(e));
                }
            }
        }
    }
    v
}

fn mudanca(camada: Camada, status: StatusMudanca, experimental: EstadoExperimental) -> Mudanca {
    Mudanca {
        alvo_tela: None,
        camada,
        experimental,
        setting: "vsync".into(),
        nome_legivel: "x".into(),
        antes: None,
        depois: None,
        motivo: String::new(),
        regra: "r".into(),
        impacto_visual: ImpactoVisual::Nenhum,
        status,
    }
}

/// Planos sem mudança, com uma de cada tipo e com duas, e jogos com arquivo de
/// cada tipo. Vai além do que o serviço manda hoje.
fn planos() -> Vec<Resposta> {
    let modelo = demonstracao::dados(Cenario::Otimizado);
    let com_arquivo = Cenario::TODOS
        .iter()
        .flat_map(|c| demonstracao::dados(*c).jogos)
        .find(|j| {
            j.config_jogo
                .as_ref()
                .is_some_and(|c| c.arquivos.iter().any(|a| !a.mudancas.is_empty()))
        })
        .expect("a demonstração tem um jogo com arquivo");
    let status = todas!(StatusMudanca: Pendente Aplicada JaNoValor Travada Recusada Falhou);
    let experimentais = todas!(EstadoExperimental: Estavel Aceitavel Aceita);
    let mut listas: Vec<Vec<Mudanca>> = vec![vec![]];
    for s in status {
        for x in experimentais {
            for c in todas!(Camada: Driver Usuario) {
                listas.push(vec![mudanca(c, s, x)]);
            }
            listas.push(vec![
                mudanca(
                    Camada::Driver,
                    StatusMudanca::Aplicada,
                    EstadoExperimental::Estavel,
                ),
                mudanca(Camada::Usuario, s, x),
            ]);
        }
    }
    let plano = |mudancas: Vec<Mudanca>, jogos| {
        Resposta::Plano(Plano {
            sistema: modelo.sistema.clone(),
            sugestoes_driver: vec![],
            gerado_unix: 1,
            perfis: vec![PlanoPerfil {
                perfil: "p".into(),
                nome_legivel: "p".into(),
                mudancas,
            }],
            reversoes: vec![],
            ignorados: vec![],
            jogos,
            adiada: None,
        })
    };
    let mut v: Vec<Resposta> = listas.into_iter().map(|l| plano(l, vec![])).collect();
    for s in status {
        for reversivel in [true, false] {
            let mut j = com_arquivo.clone();
            for a in &mut j.config_jogo.as_mut().unwrap().arquivos {
                a.reversivel = reversivel;
                for m in &mut a.mudancas {
                    m.status = s;
                }
            }
            v.push(plano(vec![], vec![j]));
        }
    }
    v.push(Resposta::erro(nvt_ipc::CodigoErro::DriverIndisponivel, "x"));
    v
}

fn saudes() -> Vec<Option<nvt_ipc::Saude>> {
    [Cenario::Piorou, Cenario::Saude]
        .into_iter()
        .map(|c| saude_da_resposta(Resposta::Saude(c.saude().unwrap())))
        .chain([None])
        .collect()
}

/// Como a tela chega a cada conexão com os mesmos dados.
fn telas(dados: &crate::modelo::Dados) -> Vec<EstadoUi> {
    let mut v = Vec::new();
    for conexao in todas!(Conexao: Conectando Servico Visualizacao Iniciando SemResposta) {
        let mut ui = EstadoUi::new();
        ui.aplicar(match conexao {
            Conexao::Servico => Evento::Servico(dados.clone()),
            outra => Evento::Visualizacao(outra, Ok(dados.clone())),
        });
        v.push(ui);
    }
    let mut ocupado = v[1].clone();
    ocupado.iniciar_acao(Comando::Reescanear);
    let mut incompativel = v[1].clone();
    incompativel.aplicar(Evento::Incompativel(Some("x".into())));
    let mut atualizado = v[1].clone();
    atualizado.aplicar(Evento::Atualizado);
    v.extend([ocupado, incompativel, atualizado]);
    v
}

/// Um controle que se alcança: o pedido que ele manda e o controle.
type Alcance = (&'static str, String);

fn nome(r: &nvt_ipc::Requisicao) -> String {
    let texto = format!("{r:?}");
    texto
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap()
        .to_owned()
}

/// O que dá para clicar com esta oferta, abrindo o painel se ele existe.
fn clicaveis(o: &Oferta) -> Vec<Alcance> {
    if !o.livre {
        return vec![];
    }
    let mut v = Vec::new();
    if let Some(ligado) = o.interruptor {
        let acao = acao_do_interruptor(!ligado);
        v.push(("otimizacao-ativa", nome(&acao.requisicao())));
    }
    if o.desfazer_pausado {
        let acao = AcaoInicio::DesfazerTudo;
        v.push(("desfazer-pausado", nome(&acao.requisicao())));
    }
    if o.painel_aberto(true) && o.aplicar == Some(BotaoAplicar::Habilitado) {
        let acao = AcaoInicio::AplicarRecomendadas;
        v.push(("aplicar-recomendadas", nome(&acao.requisicao())));
    }
    v
}

/// Tudo o que se alcança em alguma combinação de respostas, sempre pelas mesmas
/// conversões da tela (`dados_das_respostas`, `EstadoUi`, `Fatos::de_ui`).
fn alcance() -> BTreeSet<Alcance> {
    let acoes = todas!(AcaoInicio: AplicarRecomendadas DesfazerTudo VoltarAAjustar);
    let saudes = saudes();
    let historico = Resposta::Historico { entradas: vec![] };
    let planos = planos();
    let mut r = BTreeSet::new();
    for estado in estados() {
        for plano in &planos {
            let mut dados = dados_das_respostas(estado.clone(), plano.clone(), historico.clone());
            for saude in &saudes {
                dados.saude = saude.clone();
                for ui in telas(&dados) {
                    let f = Fatos::de_ui(&ui, ui.aviso_atualizado().is_some());
                    let v = veredito(&f, ui.saude().as_ref());
                    for ocupado in [None].into_iter().chain(acoes.map(Some)) {
                        r.extend(clicaveis(&oferta(&v, &f, ocupado)));
                    }
                    for a in ui
                        .jogos()
                        .iter()
                        .filter_map(|j| j.config_jogo.as_ref())
                        .flat_map(|c| &c.arquivos)
                    {
                        for m in &a.mudancas {
                            if let Some((destino, true)) = reverter(&ui, a, m) {
                                let pedido = Comando::ReverterConfigJogo { destino };
                                let req = pedido.requisicao().unwrap();
                                r.insert(("reverter-jogo", nome(&req)));
                            }
                        }
                    }
                }
            }
        }
    }
    r
}

/// Pares controle × pedido que o registro promete, e os que diz não ter caminho.
#[test]
fn o_alcance_na_tela_e_o_do_registro() {
    let pares: &[Alcance] = &[
        ("aplicar-recomendadas", "AplicarRecomendadas".into()),
        ("otimizacao-ativa", "AplicarAgora".into()),
        ("otimizacao-ativa", "RestaurarOriginal".into()),
        ("desfazer-pausado", "RestaurarOriginal".into()),
        ("reverter-jogo", "ReverterConfigJogo".into()),
    ];
    let alcance = alcance();
    let mut erros: Vec<String> = alcance
        .iter()
        .filter(|a| !pares.contains(a))
        .map(|(c, p)| format!("{c} passou a mandar {p}: inclua o par no teste"))
        .collect();
    let registro = registro();
    for par @ (controle, pedido) in pares {
        let alcanca = alcance.contains(par);
        // A entrada do pedido, ou a do próprio botão.
        let do_pedido = |f: &&varredura::Entrada| {
            f.chaves("ipc").any(|i| i == pedido) && f.chaves("controle").any(|c| c == *controle)
        };
        let Some(f) = registro.iter().find(do_pedido).or_else(|| {
            registro
                .iter()
                .find(|f| f.id.starts_with("F-UI-") && f.chaves("controle").any(|c| c == *controle))
        }) else {
            erros.push(format!(
                "nenhuma entrada cobre controle:{controle} e ipc:{pedido}"
            ));
            continue;
        };
        let com_caminho = f.ativacao == "clique" && f.estado == "ativa";
        let sem_caminho =
            f.ativacao == "sem_caminho_na_ui" && f.estado == "ativa_sem_caminho_na_ui";
        match (alcanca, com_caminho, sem_caminho) {
            (true, true, _) | (false, _, true) => {}
            (true, ..) => erros.push(format!(
                "{}: dá para chegar a {controle} ({pedido}) na tela, e o registro diz ativação \
                 {} e estado {}; deve dizer clique e ativa",
                f.id, f.ativacao, f.estado
            )),
            (false, ..) => erros.push(format!(
                "{}: nenhuma resposta do serviço leva a {controle} ({pedido}) na tela, e o \
                 registro diz ativação {} e estado {}; deve dizer sem_caminho_na_ui e \
                 ativa_sem_caminho_na_ui",
                f.id, f.ativacao, f.estado
            )),
        }
    }
    falhar(&erros, O_QUE_FAZER);
}

/// A renderização passa pelas mesmas funções que o teste de alcance usa.
#[test]
fn a_tela_usa_a_mesma_decisao_do_teste() {
    let usos = |termo: &str| -> BTreeMap<String, usize> {
        da_interface()
            .iter()
            .map(|f| {
                let n = posicoes(&f.codigo, termo)
                    .into_iter()
                    .filter(|i| !f.codigo[..*i].ends_with("fn "))
                    .count();
                (f.arquivo.replace("crates/nvt-ui/src/", ""), n)
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    };
    let mut erros = Vec::new();
    for (termo, arquivo, n) in [
        ("botoes(", "ui/inicio.rs", 1),
        ("oferta(", "ui/inicio.rs", 1),
        ("Oferta::da_janela(", "ui/jogos.rs", 1),
        ("controle_otimizacao(&oferta,", "ui/jogos.rs", 1),
        ("controle_otimizacao(", "ui/jogos.rs", 1),
        ("oferta.painel_aberto(", "ui/jogos.rs", 1),
        ("recomendacoes(&oferta,", "ui/jogos.rs", 1),
        ("recomendacoes(", "ui/jogos.rs", 1),
        ("oferta.interruptor?", "ui/inicio.rs", 1),
        ("oferta.desfazer_pausado", "ui/inicio.rs", 1),
        ("botao_desfazer_pausado(", "ui/inicio.rs", 1),
        ("acao_do_interruptor(", "ui/inicio.rs", 1),
        ("abrir_confirmacao(", "ui/inicio.rs", 2),
        (
            "AcaoInicio::DesfazerTudo => abrir_confirmacao(",
            "ui/inicio.rs",
            1,
        ),
        ("oferta.aplicar", "ui/inicio/recomendacoes.rs", 2),
        (
            "executar(AcaoInicio::AplicarRecomendadas,",
            "ui/inicio/recomendacoes.rs",
            1,
        ),
        ("aj::reverter(", "ui/jogos/detalhe.rs", 1),
        ("destino_reverter(", "arquivo_jogo.rs", 1),
        ("Comando::ReverterConfigJogo", "ui/jogos/detalhe.rs", 1),
    ] {
        let achado = usos(termo);
        let esperado = BTreeMap::from([(arquivo.to_owned(), n)]);
        // A definição e o modelo citam o comando; só a tela o cria.
        let achado: BTreeMap<_, _> = achado
            .into_iter()
            .filter(|(a, _)| a.starts_with("ui/") || a == "arquivo_jogo.rs")
            .collect();
        if achado != esperado {
            erros.push(format!(
                "`{termo}` aparece em {achado:?}, esperado {esperado:?}"
            ));
        }
    }
    falhar(
        &erros,
        "O que fazer: a tela deve decidir por `oferta` e `reverter`, as mesmas do teste de \
         alcance; se a mudança é de propósito, leve a decisão nova para elas e acerte esta lista.",
    );
}

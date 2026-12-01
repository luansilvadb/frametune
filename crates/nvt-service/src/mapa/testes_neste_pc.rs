//! Estado deste PC no comando: ponta a ponta pelo pipe de um serviço de teste,
//! degradação e agregação dos alvos.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use nvt_drs::ProfileRef;
use nvt_engine::{DriverFalso, JogoEntrada, Portao, ProcessosFalsos};
use nvt_ipc::pipe::{Cliente, ConfigCliente, ConfigServidor, Parada, Servidor};
use nvt_ipc::{CamadaMapa, EstadoMapa, ItemMapa, Requisicao, Resposta};

use super::neste_pc::{COM_FONTE, Fonte, NestePc, agregar, texto_erro};
use super::testes::{opcoes, registro};
use super::*;
use crate::laco::{self, Evento};
use crate::nucleo::{Config, Nucleo};
use crate::teste_util::{DirTemp, Memoria, coordenador, integracao};
use crate::testes_mapa::{conteudo, driver, jogos, travar_e_restaurar};

const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;

fn cfg() -> ConfigCliente {
    ConfigCliente {
        exigir_dono_privilegiado: false,
        ..ConfigCliente::default()
    }
}

fn nome_pipe(nome: &str) -> String {
    format!(r"\\.\pipe\nvt-mapa-{nome}-{}", std::process::id())
}

/// Serviço de teste no pipe, com o driver falso.
struct Teste {
    pipe: String,
    dir: DirTemp,
    tx: Sender<Evento>,
    parada: Parada,
    threads: Vec<JoinHandle<()>>,
}

impl Teste {
    fn novo(
        nome: &str,
        jogos: fn() -> Vec<JogoEntrada>,
        preparar: fn(&DriverFalso, &mut Nucleo<'_, DriverFalso>),
    ) -> Self {
        let dir = DirTemp::novo(&format!("mapa-{nome}"));
        let pipe = nome_pipe(nome);
        let (tx, rx) = mpsc::channel::<Evento>();
        let (parada, ipc) = laco::iniciar_ipc(&pipe, tx.clone()).unwrap();
        let caminho = dir.0.clone();
        let (pronto, espera) = mpsc::channel();
        let motor = thread::spawn(move || {
            let d = driver();
            let dd = d.clone();
            let mut nucleo = Nucleo::novo_com_portao(
                Box::new(move || Ok(dd.clone())),
                Box::new(jogos),
                Box::new(|| None),
                Some(caminho),
                Config::default(),
                Instant::now(),
                Portao::new(ProcessosFalsos::default()),
            )
            .unwrap();
            preparar(&d, &mut nucleo);
            let mut i = integracao(Some(coordenador(&Memoria::default())), None);
            pronto.send(()).unwrap();
            laco::laco_principal(
                &mut laco::Atendimento {
                    nucleo: &mut nucleo,
                    integracao: &mut i,
                },
                &rx,
            );
        });
        espera.recv().unwrap();
        Self {
            pipe,
            dir,
            tx,
            parada,
            threads: vec![motor, ipc],
        }
    }

    fn pedir(&self, req: &Requisicao) -> Resposta {
        let mut c = Cliente::conectar(&self.pipe, &cfg()).unwrap();
        c.requisitar(req).unwrap()
    }

    /// Agente desta sessão, com a captura histórica ligada.
    fn agente(&self) {
        let r = self.pedir(&Requisicao::AgenteConsultar {
            fatos: nvt_ipc::FatosUsuario {
                config_jogo: vec![],
                tela: nvt_ipc::Fato::Desconhecido,
                mouse: nvt_ipc::Fato::Desconhecido,
                swap_effect_upgrade: nvt_ipc::Fato::Desconhecido,
                captura_historica: nvt_ipc::Fato::Conhecido(1),
                diagnosticos: vec![],
                gestao: vec![],
            },
            ultima_tarefa: None,
            geracao_restaurada: 0,
        });
        assert!(matches!(r, Resposta::PlanoAgente(_)));
    }

    fn consultar(&self) -> NestePc {
        NestePc::consultar_com(&self.pipe, Path::new("inexistente"), &cfg())
    }
}

impl Drop for Teste {
    fn drop(&mut self) {
        let _ = self.tx.send(Evento::Parar);
        self.parada.parar();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn confere_tamanho(s: &str) {
    let linhas = s.lines().count();
    assert!(linhas <= 60, "{linhas} linhas:\n{s}");
    for l in s.lines() {
        assert!(l.chars().count() <= mostrar::LARGURA, "{l}");
    }
}

#[test]
fn ponta_a_ponta_pelo_pipe_sem_gravar_nada() {
    let t = Teste::novo("fim", jogos, |d, n| {
        d.falhar_gravacao_de(&[PRESET]);
        n.iniciar(Instant::now());
        d.mudar_pelo_usuario(&ProfileRef::Base, VSYNC, VSYNC_ON);
        n.ciclo(Instant::now(), "teste");
    });
    t.agente();
    let antes = conteudo(&t.dir.0);
    let pc = t.consultar();
    assert_eq!(pc.fonte, Fonte::Servico, "{:?}", pc.motivo);
    let resumo = texto(&opcoes(&[]), &pc).unwrap();
    println!("{resumo}");
    confere_tamanho(&resumo);
    for trecho in [
        "NESTE PC AGORA: ajustes automáticos ligados; agente rodando; driver 621.40; NVIDIA",
        "  Driver     Liga o modo de baixa latência do driver para todos os jogos: padrão -> ultra",
        "  Falhou     Força um preset do DLSS em placas RTX 20 (1 de 2 jogos): gravação de dlss_preset",
        "  Travado    Escolha sem sincronismo: menor atraso, sem V-Sync e sem G-SYNC: fica forçado ligado",
        "  Sem aceite 1 experimental",
        "  Windows    nada mudado pelo app",
        "  Por fora   1 mudança(s)",
    ] {
        assert!(resumo.contains(trecho), "{trecho}\n{resumo}");
    }
    assert!(!resumo.contains('…'), "texto cortado:\n{resumo}");
    let lista = texto(&opcoes(&["--neste-pc"]), &pc).unwrap();
    for id in ["F-DRV-03", "F-DRV-08", "F-DRV-10", "F-DRV-19"] {
        assert!(lista.contains(id), "{id}\n{lista}");
    }
    for id in ["F-DRV-20", "F-WIN-23", "F-UI-03"] {
        assert!(!lista.contains(id), "{id}\n{lista}");
    }
    let detalhe = texto(&opcoes(&["--detalhe", "F-DRV-08"]), &pc).unwrap();
    confere_tamanho(&detalhe);
    for trecho in ["- WARDOGS,", "falhou", "- League of Legends: não se aplica"] {
        assert!(detalhe.contains(trecho), "{trecho}\n{detalhe}");
    }
    let json = texto(&opcoes(&["--json"]), &pc).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["neste_pc"]["fonte"], "servico");
    assert!(v["neste_pc"]["cabecalho"]["estado"]["gpu"].is_object());
    let itens: usize = v["funcionalidades"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["neste_pc"]["itens"].as_array().unwrap().len())
        .sum();
    assert_eq!(
        itens,
        pc.itens.len(),
        "todo item está em uma funcionalidade"
    );
    assert_eq!(conteudo(&t.dir.0), antes);
}

#[test]
fn muitos_jogos_chegam_em_paginas_e_o_resumo_continua_curto() {
    fn muitos() -> Vec<JogoEntrada> {
        (0..900)
            .map(|n| {
                JogoEntrada::new(
                    format!("Jogo {n} {}", "nome comprido ".repeat(9)),
                    format!("jogo{n}.exe"),
                )
            })
            .collect()
    }
    let t = Teste::novo("muitos", muitos, |_, n| n.iniciar(Instant::now()));
    let Resposta::Mapa(p) = t.pedir(&Requisicao::ObterMapa { inicio: 0 }) else {
        panic!("esperava mapa");
    };
    assert!(p.proximo.is_some(), "uma página só: {} itens", p.total);
    let pc = t.consultar();
    assert_eq!(pc.fonte, Fonte::Servico, "{:?}", pc.motivo);
    assert_eq!(pc.itens.len(), p.total as usize);
    confere_tamanho(&texto(&opcoes(&[]), &pc).unwrap());
}

#[test]
fn servico_parado_le_o_registro_salvo_sem_criar_nada() {
    let t = Teste::novo("parado", jogos, |_, n| n.iniciar(Instant::now()));
    let (dir, pipe) = (t.dir.0.clone(), nome_pipe("ninguem"));
    let antes = conteudo(&dir);
    let pc = NestePc::consultar_com(&pipe, &dir, &cfg());
    assert_eq!((pc.fonte, &pc.sem_disco), (Fonte::Disco, &None));
    let s = texto(&opcoes(&[]), &pc).unwrap();
    confere_tamanho(&s);
    for trecho in [
        "NESTE PC AGORA: não disponível (o serviço não está rodando)",
        "gravado(s) pelo app no driver, sem conferir",
        "não disponível sem o serviço",
    ] {
        assert!(s.contains(trecho), "{trecho}\n{s}");
    }
    // Todas as regras continuam com estado e motivo.
    for f in registro().funcionalidades {
        let aqui = pc.aqui(&f);
        assert!(!aqui.resumo.is_empty() && !aqui.disponivel, "{}", f.id);
        assert!(f.chaves("regra").next().is_none() || !aqui.itens.is_empty());
    }
    assert_eq!(conteudo(&dir), antes);

    // Corrompido: diz o que não deu para ler e não mexe.
    for arq in ["estado.json", "servico.json", "servico.anterior.json"] {
        std::fs::write(dir.join(arq), "{").unwrap();
    }
    let antes = conteudo(&dir);
    let pc = NestePc::consultar_com(&pipe, &dir, &cfg());
    assert!(
        pc.sem_disco
            .as_deref()
            .unwrap()
            .contains("não pôde ser lido")
    );
    confere_tamanho(&texto(&opcoes(&[]), &pc).unwrap());
    assert_eq!(conteudo(&dir), antes);

    // Sem pasta.
    let sem = DirTemp::novo("mapa-sem-pasta");
    let pc = NestePc::consultar_com(&pipe, &sem.0, &cfg());
    assert_eq!(
        pc.sem_disco.as_deref(),
        Some("não há dados salvos neste PC")
    );
    let s = texto(&opcoes(&["--neste-pc"]), &pc).unwrap();
    assert!(s.contains("Nenhuma funcionalidade com efeito"), "{s}");
    assert!(!sem.0.exists());
}

/// Servidor que responde sempre o mesmo, guardando o que foi pedido.
fn servidor(nome: &str, resposta: Resposta) -> (String, Parada, JoinHandle<Vec<Requisicao>>) {
    let pipe = nome_pipe(nome);
    let parada = Parada::nova().unwrap();
    let mut s = Servidor::criar(&pipe, ConfigServidor::default(), parada.clone()).unwrap();
    let h = thread::spawn(move || {
        let mut pedidos = Vec::new();
        s.executar(&mut |_, req: Requisicao| {
            pedidos.push(req);
            resposta.clone()
        })
        .unwrap();
        pedidos
    });
    (pipe, parada, h)
}

#[test]
fn recusa_resposta_estranha_e_impostor_degradam_e_so_obter_mapa_e_pedido() {
    let sem = PathBuf::from("inexistente");
    let erro = Resposta::erro(nvt_ipc::CodigoErro::Interno, "diretório inseguro");
    for (nome, resposta, motivo) in [
        ("recusa", erro, "o serviço recusou: diretório inseguro"),
        ("outra", Resposta::Ok, "o serviço respondeu outra coisa"),
    ] {
        let (pipe, parada, h) = servidor(nome, resposta);
        let pc = NestePc::consultar_com(&pipe, &sem, &cfg());
        assert_eq!(pc.motivo.as_deref(), Some(motivo));
        confere_tamanho(&texto(&opcoes(&[]), &pc).unwrap());
        parada.parar();
        assert_eq!(h.join().unwrap(), [Requisicao::ObterMapa { inicio: 0 }]);
    }
    // No código do comando, nenhuma outra requisição é nomeada.
    for fonte in [
        include_str!("mod.rs"),
        include_str!("bloco.rs"),
        include_str!("mostrar.rs"),
        include_str!("neste_pc.rs"),
        include_str!("registro.rs"),
        include_str!("regras.rs"),
    ] {
        for trecho in ["Requisicao::", "Self::Obter", "Self::Aplicar"] {
            for (i, _) in fonte.match_indices(trecho) {
                assert!(
                    fonte[i..].starts_with("Self::ObterMapa {"),
                    "{}",
                    &fonte[i..]
                );
            }
        }
    }
}

#[test]
fn protocolo_de_outra_versao_degrada_com_o_motivo() {
    // O que um serviço v8 responde, seja qual for o pedido.
    let e = nvt_ipc::decodificar::<Resposta>(br#"{"versao":8,"corpo":{"tipo":"ok"}}"#);
    let motivo = texto_erro(&e.unwrap_err());
    assert_eq!(
        motivo,
        "o serviço instalado é mais antigo que este comando: fala o protocolo 8, não o 9"
    );
}

fn item(alvo: &str, setting: &str, estado: EstadoMapa, motivo: Option<&str>) -> ItemMapa {
    ItemMapa {
        camada: CamadaMapa::Driver,
        regra: Some("r".into()),
        preferencia: None,
        alvo: alvo.into(),
        nome_alvo: alvo.into(),
        setting: Some(setting.into()),
        nome_setting: setting.into(),
        estado,
        motivo: motivo.map(str::to_owned),
        antes: Some("a".into()),
        depois: Some("b".into()),
        falha: None,
        aceite: None,
    }
}

#[test]
fn alvos_agregados() {
    let mut v: Vec<_> = ["A", "B", "C"]
        .iter()
        .flat_map(|j| {
            [
                item(j, "x", EstadoMapa::Aplicado, None),
                item(j, "y", EstadoMapa::Aplicado, None),
            ]
        })
        .collect();
    v.push(item("D", "x", EstadoMapa::Falhou, Some("negado")));
    let mut e = item("E", "x", EstadoMapa::NaoSeAplica, Some("sem DLSS"));
    (e.antes, e.depois) = (None, None);
    v.push(e);
    assert_eq!(
        agregar(&v.iter().collect::<Vec<_>>()),
        "falhou em 1 de 5 jogos: a -> b (negado); aplicado pelo app em 3 de 5 jogos: a -> b; \
         não se aplica em 1 de 5 jogos (sem DLSS)"
    );
    let um = [item("global", "x", EstadoMapa::Aplicado, None)];
    assert_eq!(agregar(&[&um[0]]), "aplicado pelo app: a -> b");
}

#[test]
fn o_que_tem_leitura_ao_vivo_existe_no_registro_e_so_isso_e_inventado() {
    let r = registro();
    for id in COM_FONTE {
        assert!(r.funcionalidades.iter().any(|f| f.id == *id), "{id}");
    }
    let t = Teste::novo("vivo", jogos, |_, n| n.iniciar(Instant::now()));
    let pc = t.consultar();
    for f in r
        .funcionalidades
        .iter()
        .filter(|f| f.chaves("regra").next().is_none())
    {
        let aqui = pc.aqui(f);
        let com_fonte = COM_FONTE.contains(&f.id.as_str());
        assert_eq!(aqui.disponivel, com_fonte, "{}: {}", f.id, aqui.resumo);
    }
}

#[test]
fn trava_fora_do_plano_conta_e_sem_driver_nao_se_diz_nada_travado() {
    let t = Teste::novo("trava", jogos, |d, n| {
        n.iniciar(Instant::now());
        d.mudar_pelo_usuario(&ProfileRef::Named("Wardogs".into()), PRESET, 11);
        n.ciclo(Instant::now(), "teste");
        let _ = n.tratar(
            Requisicao::DefinirPreferencias {
                sincronismo: nvt_ipc::Sincronismo::Desligado,
                qualidade: nvt_ipc::Qualidade::Qualidade,
                limite_fps: None,
            },
            Instant::now(),
        );
    });
    let r = registro();
    let f = r.funcionalidades.iter().find(|f| f.id == "F-DRV-10");
    let f = f.unwrap();
    let mut pc = t.consultar();
    let aqui = pc.aqui(f);
    assert_eq!(aqui.resumo, "1 ajuste(s) travado(s)");
    assert!(aqui.efeito && aqui.itens.len() == 1);
    let resumo = texto(&opcoes(&[]), &pc).unwrap();
    confere_tamanho(&resumo);
    assert!(resumo.contains("fica modelo K"), "{resumo}");
    // Sem o driver, o serviço diz o que o estado dele guarda.
    let motivo = Some("sem NVAPI".to_owned());
    pc.cabecalho.as_mut().unwrap().camadas[0].motivo = motivo;
    let resumo = pc.aqui(f).resumo;
    assert!(
        resumo.starts_with("1 ajuste(s) travado(s)") && resumo.contains("sem conferir"),
        "{resumo}"
    );
    pc.itens.clear();
    assert_eq!(pc.aqui(f).resumo, "não disponível: sem NVAPI");
    // Sem o serviço: a trava salva, e ela não é "gravado pelo app".
    let pc = NestePc::consultar_com(&nome_pipe("ninguem-trava"), &t.dir.0, &cfg());
    let resumo = pc.aqui(f).resumo;
    assert!(resumo.starts_with("travado"), "{resumo}");
    let gravados = pc
        .itens
        .iter()
        .filter(|i| i.estado != EstadoMapa::Travado && i.depois.is_some())
        .count();
    let frase = format!("{gravados} ajuste(s) gravado(s) pelo app");
    let s = texto(&opcoes(&[]), &pc).unwrap();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(s.contains(&frase), "{frase}\n{s}");
}

#[test]
fn travado_diz_o_valor_de_agora_e_o_que_o_app_poria() {
    let t = Teste::novo("travados", jogos, travar_e_restaurar);
    let pc = t.consultar();
    let mut tudo = String::new();
    for id in ["F-DRV-03", "F-DRV-19"] {
        let s = texto(&opcoes(&["--detalhe", id]), &pc).unwrap();
        println!("{s}");
        tudo += &s;
    }
    let resumo = texto(&opcoes(&[]), &pc).unwrap();
    println!("{resumo}");
    confere_tamanho(&resumo);
    let junto = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (tudo, resumo) = (junto(&tudo), junto(&resumo));
    for trecho in [
        "Neste PC travado: fica padrão (o app poria ultra), fica padrão (o app poria ligado) (a \
         pessoa tinha travado em ligado, desligado; veja --detalhe)",
        "- todos os jogos, Ultra Low Latency - CPL State: travado: fica padrão (o app poria ultra) \
         (a pessoa tinha travado em ligado; mudança manual",
        "- todos os jogos, Ultra Low Latency - Enabled: travado: fica padrão (o app poria ligado) \
         (a pessoa tinha travado em desligado; mudança manual",
        "- todos os jogos, Vertical Sync: travado: fica forçado ligado (o app poria forçado \
         desligado) (mudança manual",
    ] {
        assert!(tudo.contains(trecho), "{trecho}\n{tudo}");
    }
    let trecho = "Travado 2 ajustes, como Liga o modo de baixa latência do driver para todos os \
                  jogos: fica padrão (o app poria ultra), fica padrão (o app poria ligado); a \
                  pessoa tinha travado em ligado, desligado";
    assert!(resumo.contains(trecho), "{resumo}");
    let json = texto(&opcoes(&["--json"]), &pc).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let itens: Vec<_> = v["funcionalidades"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|f| f["neste_pc"]["itens"].as_array().unwrap())
        .filter(|i| i["estado"] == "travado")
        .map(|i| (i["antes"].as_str(), i["depois"].as_str()))
        .collect();
    let (padrao, ligado) = (Some("padrão"), Some("ligado"));
    assert_eq!(
        itens,
        [
            (padrao, Some("ultra")),
            (padrao, ligado),
            (Some("forçado ligado"), Some("forçado desligado")),
        ]
    );
}

/// Sem o valor de agora (serviço antigo, leitura que falhou): nunca `-> Y`.
#[test]
fn travado_sem_valor_conhecido_nao_parece_aplicado() {
    let mut i = crate::nucleo::item(
        CamadaMapa::Driver,
        Some("r"),
        ("global", "todos os jogos"),
        EstadoMapa::Travado,
        None,
    );
    i.depois = Some("ultra".into());
    assert_eq!(
        agregar(&[&i]),
        "travado: fica como está (o app poria ultra)"
    );
}

#[test]
fn sem_servico_nao_consulta_e_nao_combina_com_neste_pc() {
    use clap::Parser;
    let pc = NestePc::so_registro();
    assert!(pc.itens.is_empty() && pc.cabecalho.is_none());
    let s = texto(&opcoes(&["--sem-servico"]), &pc).unwrap();
    assert!(
        s.contains("NESTE PC AGORA: não consultado (--sem-servico)"),
        "{s}"
    );
    let args = ["nvt-service", "mapa", "--sem-servico", "--neste-pc"];
    assert!(crate::Cli::try_parse_from(args).is_err());
    assert!(opcoes(&["--tudo"]).so_do_registro());
    assert!(!opcoes(&["--json"]).so_do_registro());
    assert!(!opcoes(&["--busca", "x", "--neste-pc"]).so_do_registro());
}

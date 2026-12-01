//! `ObterMapa` no serviço: estados da camada do driver, quem vê o quê e nenhuma
//! gravação (driver, disco, agendamentos).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nvt_core::{Api, Versao};
use nvt_drs::{FonteFalsa, ProfileRef, VrrBruto};
use nvt_engine::{DriverFalso, JogoEntrada, Portao};
use nvt_ipc::pipe::IdentidadeCliente;
use nvt_ipc::{
    CamadaMapa, EstadoMapa as E, ItemMapa, MotivoPausa, PaginaMapa, Requisicao, Resposta,
};

use crate::laco::{Atendente, Atendimento, Integracao};
use crate::nucleo::{Config, EstadoServico, Nucleo};
use crate::teste_util::{DirTemp, Memoria, cliente, coordenador, integracao};

const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;
const LL_CPL: u32 = 0x0005_F543;
const LL_LIGADO: u32 = 0x1083_5000;
const BASE: ProfileRef = ProfileRef::Base;
const GSYNC_LIMITE: &str = "sincronismo-gsync-limite";
const CAPTURA: &str = "windows-captura-historica-off";

pub(crate) fn driver() -> DriverFalso {
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    d.adicionar_perfil_predefinido("Wardogs", &["wardogs.exe"], &[]);
    d.adicionar_perfil_predefinido("League of Legends", &["League of Legends.exe"], &[]);
    d
}

pub(crate) fn jogos() -> Vec<JogoEntrada> {
    let mut w = JogoEntrada::new("WARDOGS", "wardogs.exe");
    w.api = Api::Dx12;
    w.dlss = Some(Versao::new(310, 6, 0, 0));
    vec![
        w,
        JogoEntrada::new("League of Legends", "League of Legends.exe"),
    ]
}

#[derive(Clone, Default)]
struct Processos(Arc<Mutex<Vec<String>>>);

impl nvt_engine::FonteProcessos for Processos {
    fn processos(&self) -> Vec<nvt_engine::Processo> {
        let nomes = self.0.lock().unwrap();
        let n = nomes.iter().enumerate();
        n.map(|(i, n)| nvt_engine::Processo::new(n.clone(), i as u32 + 10, 0))
            .collect()
    }
}

/// Motor sobre o falso, com contagem de sessões do driver abertas e varreduras.
struct Cena {
    d: DriverFalso,
    dir: DirTemp,
    p: Processos,
    sessoes: Rc<Cell<u32>>,
    varreduras: Rc<Cell<u32>>,
    t: Instant,
}

impl Cena {
    fn nova() -> Self {
        Self {
            d: driver(),
            dir: DirTemp::novo("mapa"),
            p: Processos::default(),
            sessoes: Rc::default(),
            varreduras: Rc::default(),
            t: Instant::now(),
        }
    }

    fn nucleo<'a>(&self, cfg: Config) -> Nucleo<'a, DriverFalso> {
        let (d, sessoes) = (self.d.clone(), self.sessoes.clone());
        let varreduras = self.varreduras.clone();
        Nucleo::novo_com_portao(
            Box::new(move || {
                sessoes.set(sessoes.get() + 1);
                Ok(d.clone())
            }),
            Box::new(move || {
                varreduras.set(varreduras.get() + 1);
                jogos()
            }),
            Box::new(|| None),
            Some(self.dir.0.clone()),
            cfg,
            self.t,
            Portao::new(self.p.clone()),
        )
        .expect("núcleo")
    }

    fn iniciado<'a>(&self) -> Nucleo<'a, DriverFalso> {
        let mut n = self.nucleo(Config::default());
        n.iniciar(self.t);
        n
    }

    fn efeitos(&self) -> (usize, usize, u32, u32) {
        (
            self.d.gravacoes(),
            self.d.salvamentos(),
            self.sessoes.get(),
            self.varreduras.get(),
        )
    }
}

fn pagina(r: Resposta) -> PaginaMapa {
    match r {
        Resposta::Mapa(p) => *p,
        outra => panic!("esperava mapa, veio {outra:?}"),
    }
}

/// O pedido pelo caminho do laço, para `quem`.
fn mapa_de(
    n: &mut Nucleo<'_, DriverFalso>,
    i: &mut Integracao,
    quem: &IdentidadeCliente,
    t: Instant,
) -> PaginaMapa {
    let mut a = Atendimento {
        nucleo: n,
        integracao: i,
    };
    pagina(a.tratar(quem.clone(), Requisicao::ObterMapa { inicio: 0 }, t))
}

fn mapa(n: &mut Nucleo<'_, DriverFalso>, t: Instant) -> PaginaMapa {
    mapa_de(n, &mut Integracao::default(), &cliente("S-1", 1), t)
}

fn item<'a>(p: &'a PaginaMapa, regra: &str, alvo: &str, setting: Option<&str>) -> &'a ItemMapa {
    let mut achados = p.itens.iter().filter(|i| {
        i.camada == CamadaMapa::Driver
            && i.regra.as_deref() == Some(regra)
            && i.alvo == alvo
            && (setting.is_none() || i.setting.as_deref() == setting)
    });
    let achado = achados.next();
    achado.unwrap_or_else(|| panic!("{regra}/{alvo}/{setting:?} em {:#?}", p.itens))
}

fn vsync(p: &PaginaMapa) -> &ItemMapa {
    item(p, "sincronismo-sem-sync", "global", Some("vsync"))
}

fn preset(p: &PaginaMapa) -> &ItemMapa {
    item(p, "dlss-preset-e-turing", "Wardogs", Some("dlss_preset"))
}

/// Nome e conteúdo de todos os arquivos de `dir` (ausente = `None`).
pub(crate) fn conteudo(dir: &Path) -> Option<BTreeMap<String, Vec<u8>>> {
    let mut v = BTreeMap::new();
    for e in std::fs::read_dir(dir).ok()? {
        let e = e.unwrap();
        let nome = e.file_name().to_string_lossy().into_owned();
        if e.file_type().unwrap().is_dir() {
            for (n, c) in conteudo(&e.path()).unwrap() {
                v.insert(format!("{nome}/{n}"), c);
            }
        } else {
            v.insert(nome, std::fs::read(e.path()).unwrap());
        }
    }
    Some(v)
}

// ── Estados ────────────────────────────────────────────────────────────────

#[test]
fn aplicado_ja_estava_e_nao_se_aplica_com_motivo_em_toda_regra() {
    let c = Cena::nova();
    c.d.mudar_pelo_usuario(&BASE, 0x0019_8FFF, 1);
    let mut n = c.iniciado();
    let p = mapa(&mut n, c.t);
    let v = vsync(&p);
    assert_eq!(v.estado, E::Aplicado);
    assert_eq!(v.antes.as_deref(), Some("padrão"));
    assert_eq!(v.depois.as_deref(), Some("forçado desligado"));
    assert_eq!(v.preferencia.as_deref(), Some("sincronismo"));
    assert_eq!(preset(&p).estado, E::Aplicado);
    assert_eq!(preset(&p).nome_alvo, "WARDOGS");
    let shader = item(&p, "baseline-shader-cache", "global", None);
    assert_eq!((shader.estado, &shader.antes), (E::JaEstava, &None));
    assert_eq!(shader.depois.as_deref(), Some("ligado"));
    // Global e por jogo, com o motivo.
    let gsync = item(&p, "sincronismo-gsync", "global", None);
    assert_eq!(gsync.estado, E::NaoSeAplica);
    let motivo = gsync.motivo.as_deref().unwrap();
    assert!(motivo.contains("sincronismo escolhido"), "{motivo}");
    let lol = item(&p, "dlss-preset-e-turing", "League of Legends", None);
    assert_eq!(lol.estado, E::NaoSeAplica);
    assert_eq!(lol.motivo.as_deref(), Some("o jogo não tem DLSS"));
    // Toda regra do driver aparece, e nada que não se aplica fica sem motivo.
    for r in &nvt_core::ConjuntoRegras::embutido().unwrap().regras {
        assert!(
            p.itens.iter().any(|i| i.regra.as_deref() == Some(&r.id)),
            "{}",
            r.id
        );
    }
    for i in &p.itens {
        assert!(i.estado != E::NaoSeAplica || i.motivo.is_some(), "{i:?}");
    }
    let c = &p.cabecalho;
    assert!(c.estado.driver.is_some() && c.varredura_unix.is_some());
    assert!(c.driver_lido_unix.is_some());
}

#[test]
fn jogo_aberto_e_pendente_com_os_processos() {
    let c = Cena::nova();
    c.p.0.lock().unwrap().push("wardogs.exe".into());
    let mut n = c.iniciado();
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).estado, E::PendenteJogoAberto);
    let motivo = vsync(&p).motivo.as_deref().unwrap();
    assert!(motivo.contains("wardogs.exe"), "{motivo}");
    assert_eq!(vsync(&p).antes.as_deref(), Some("a cargo do jogo"));
    assert!(p.cabecalho.estado.adiamento.is_some());
}

#[test]
fn falha_de_gravacao_fica_com_motivo_e_sai_quando_da_certo() {
    let c = Cena::nova();
    c.d.falhar_gravacao_de(&[PRESET]);
    let mut n = c.iniciado();
    let p = mapa(&mut n, c.t);
    let i = preset(&p);
    assert_eq!(i.estado, E::Falhou);
    let f = i.falha.as_ref().unwrap();
    assert!(f.motivo.contains("falha simulada"), "{}", f.motivo);
    assert!(f.quando_unix.is_some());
    assert_eq!(vsync(&p).estado, E::Aplicado, "o resto seguiu");
    c.d.falhar_gravacao_de(&[]);
    n.ciclo(c.t, "teste");
    let p = mapa(&mut n, c.t);
    assert_eq!((preset(&p).estado, &preset(&p).falha), (E::Aplicado, &None));
}

#[test]
fn perfil_ilegivel_e_nao_disponivel_so_nele() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.d.falhar_perfil(Some("Wardogs"));
    let p = mapa(&mut n, c.t);
    let i = item(&p, "dlss-preset-e-turing", "WARDOGS", None);
    assert_eq!(i.estado, E::NaoDisponivel);
    assert!(i.motivo.as_deref().unwrap().contains("falha simulada"));
    assert_eq!(vsync(&p).estado, E::Aplicado);
}

#[test]
fn travado_mostra_o_valor_da_pessoa_e_o_do_app() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    n.ciclo(c.t, "teste");
    let p = mapa(&mut n, c.t);
    let i = vsync(&p);
    assert_eq!(i.estado, E::Travado);
    assert_eq!(i.antes.as_deref(), Some("forçado ligado"));
    assert_eq!(i.depois.as_deref(), Some("forçado desligado"));
    assert!(i.motivo.is_some());
    assert_eq!(p.cabecalho.estado.alertas_deriva.len(), 1);
}

/// O caso real: baixa latência travada e depois restaurada no painel (nada
/// gravado no driver), V-Sync travado e ainda no valor da pessoa.
pub(crate) fn travar_e_restaurar(d: &DriverFalso, n: &mut Nucleo<'_, DriverFalso>) {
    let t = Instant::now();
    n.iniciar(t);
    for (id, v) in [(LL_CPL, 1), (LL_LIGADO, 0), (VSYNC, VSYNC_ON)] {
        d.mudar_pelo_usuario(&BASE, id, v);
    }
    n.ciclo(t, "teste");
    assert_eq!(n.engine().estado().travadas.len(), 3);
    for id in [LL_CPL, LL_LIGADO] {
        d.remover_pelo_usuario(&BASE, id);
    }
    n.ciclo(t, "teste");
}

#[test]
fn travado_sem_valor_no_driver_fica_no_padrao_e_diz_a_trava() {
    let c = Cena::nova();
    let mut n = c.nucleo(Config::default());
    travar_e_restaurar(&c.d, &mut n);
    let p = mapa(&mut n, c.t);
    for (setting, app, trava) in [
        ("low_latency_cpl", "ultra", "ligado"),
        ("low_latency_enabled", "ligado", "desligado"),
    ] {
        let i = item(&p, "baseline-baixa-latencia-ultra", "global", Some(setting));
        assert_eq!(i.estado, E::Travado);
        assert_eq!(i.antes.as_deref(), Some("padrão"), "{setting}");
        assert_eq!(i.depois.as_deref(), Some(app));
        let motivo = i.motivo.as_deref().unwrap();
        let inicio = format!("a pessoa tinha travado em {trava}; ");
        assert!(motivo.starts_with(&inicio), "{motivo}");
    }
    // Com padrão do driver conhecido também: ninguém gravou.
    c.d.remover_pelo_usuario(&BASE, VSYNC);
    n.ciclo(c.t, "teste");
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).antes.as_deref(), Some("padrão"));
    let motivo = vsync(&p).motivo.as_deref().unwrap();
    assert!(
        motivo.starts_with("a pessoa tinha travado em forçado ligado; "),
        "{motivo}"
    );
}

#[test]
fn travado_no_valor_da_trava_nao_diz_nada_a_mais() {
    let c = Cena::nova();
    let mut n = c.nucleo(Config::default());
    travar_e_restaurar(&c.d, &mut n);
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).antes.as_deref(), Some("forçado ligado"));
    let motivo = vsync(&p).motivo.as_deref().unwrap();
    assert!(!motivo.contains("tinha travado"), "{motivo}");
    assert!(!motivo.contains("sem conferir"), "{motivo}");
    // Travado pela interface no padrão do driver: também é o valor da trava.
    let req = Requisicao::DestravarSetting {
        perfil: "global".into(),
        setting: "low_latency_cpl".into(),
    };
    let _ = n.tratar(req, c.t);
    c.d.remover_pelo_usuario(&BASE, LL_CPL);
    let req = Requisicao::TravarSetting {
        perfil: "global".into(),
        setting: "low_latency_cpl".into(),
    };
    assert_eq!(n.tratar(req, c.t), Resposta::Ok);
    let p = mapa(&mut n, c.t);
    let i = item(
        &p,
        "baseline-baixa-latencia-ultra",
        "global",
        Some("low_latency_cpl"),
    );
    assert_eq!(i.antes.as_deref(), Some("padrão"));
    let motivo = i.motivo.as_deref().unwrap();
    assert!(!motivo.contains("tinha travado"), "{motivo}");
}

#[test]
fn travado_em_outro_valor_mostra_o_lido_e_diz_a_trava() {
    let c = Cena::nova();
    let mut n = c.nucleo(Config::default());
    travar_e_restaurar(&c.d, &mut n);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_APP);
    n.ciclo(c.t, "teste");
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).antes.as_deref(), Some("a cargo do jogo"));
    let motivo = vsync(&p).motivo.as_deref().unwrap();
    assert!(
        motivo.starts_with("a pessoa tinha travado em forçado ligado; "),
        "{motivo}"
    );
}

/// Valor que não é do próprio perfil: de onde ele vem.
#[test]
fn travado_com_valor_herdado_diz_a_camada() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    let perfil = ProfileRef::Named("Wardogs".into());
    c.d.mudar_pelo_usuario(&perfil, PRESET, 11);
    n.ciclo(c.t, "teste");
    c.d.remover_pelo_usuario(&perfil, PRESET);
    c.d.mudar_pelo_usuario(&BASE, PRESET, 11);
    n.ciclo(c.t, "teste");
    let p = mapa(&mut n, c.t);
    let i = preset(&p);
    assert_eq!(i.estado, E::Travado);
    assert_eq!(i.antes.as_deref(), Some("modelo K, do perfil global"));
    let motivo = i.motivo.as_deref().unwrap();
    assert!(!motivo.contains("tinha travado"), "{motivo}");
}

#[test]
fn trava_fora_do_plano_diz_o_valor_de_agora_e_o_da_trava() {
    let c = Cena::nova();
    let mut n = travado_e_fora_do_plano(&c);
    let perfil = ProfileRef::Named("Wardogs".into());
    for (lido, texto) in [(Some(5), "modelo E"), (None, "padrão")] {
        match lido {
            Some(v) => c.d.mudar_pelo_usuario(&perfil, PRESET, v),
            None => c.d.remover_pelo_usuario(&perfil, PRESET),
        }
        n.ciclo(c.t, "teste");
        let p = mapa(&mut n, c.t);
        let i = p.itens.iter().find(|i| i.estado == E::Travado).unwrap();
        assert_eq!((i.antes.as_deref(), &i.depois), (Some(texto), &None));
        let motivo = i.motivo.as_deref().unwrap();
        assert!(
            motivo.starts_with("a pessoa tinha travado em modelo K; ")
                && motivo.ends_with("; fora do plano de agora"),
            "{motivo}"
        );
    }
}

#[test]
fn pausado_pelo_desfazer() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).estado, E::Pausado);
    assert!(vsync(&p).motivo.as_deref().unwrap().contains("Desfazer"));
    assert_eq!(p.cabecalho.estado.motivo_pausa, Some(MotivoPausa::Desfazer));
}

#[test]
fn desfazer_pendente_diz_o_que_ainda_vale_e_vai_voltar() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.d.falhar_perfil(Some("Wardogs"));
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    c.d.falhar_perfil(None);
    let p = mapa(&mut n, c.t);
    assert_eq!(preset(&p).estado, E::Aplicado);
    let motivo = preset(&p).motivo.as_deref().unwrap();
    assert!(motivo.contains("Desfazer pendente"), "{motivo}");
    assert_eq!(vsync(&p).estado, E::Pausado, "o resto já voltou");
    let r = p.cabecalho.estado.restauracao.as_ref().unwrap();
    assert_eq!(r.falha.as_ref().unwrap().tentativas, 1);
    assert!(!p.cabecalho.estado.avisos.is_empty());
}

#[test]
fn reversao_pendente_e_gravado_de_jogo_que_sumiu_aparecem() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.p.0.lock().unwrap().push("wardogs.exe".into());
    let req = Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::Desligado,
        qualidade: nvt_ipc::Qualidade::Qualidade,
        limite_fps: None,
    };
    let _ = n.tratar(req, c.t);
    let p = mapa(&mut n, c.t);
    let i = preset(&p);
    assert_eq!(i.estado, E::PendenteJogoAberto);
    assert_eq!(i.depois.as_deref(), Some("padrão"));
    assert!(i.motivo.as_deref().unwrap().starts_with("saiu do plano"));
    drop(n);
    // Jogo que a procura não acha mais: o gravado continua valendo.
    let d = c.d.clone();
    let mut n = Nucleo::novo_com_portao(
        Box::new(move || Ok(d.clone())),
        Box::new(Vec::new),
        Box::new(|| None),
        Some(c.dir.0.clone()),
        Config::default(),
        c.t,
        Portao::new(Processos::default()),
    )
    .unwrap();
    n.iniciar(c.t);
    let p = mapa(&mut n, c.t);
    let i = item(&p, "dlss-preset-e-turing", "Wardogs", Some("dlss_preset"));
    assert_eq!(i.estado, E::Aplicado);
    assert!(i.motivo.as_deref().unwrap().contains("fora do plano"));
}

// ── Travas, Desfazer e mudança por fora ────────────────────────────────────

fn preferir(qualidade: nvt_ipc::Qualidade) -> Requisicao {
    Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::Desligado,
        qualidade,
        limite_fps: None,
    }
}

/// Travada pela pessoa no perfil do Wardogs, e o perfil Alta fidelidade.
fn travado_e_fora_do_plano<'a>(c: &Cena) -> Nucleo<'a, DriverFalso> {
    let mut n = c.iniciado();
    c.d.mudar_pelo_usuario(&ProfileRef::Named("Wardogs".into()), PRESET, 11);
    n.ciclo(c.t, "teste");
    assert_eq!(n.engine().estado().travadas.len(), 1);
    let req = preferir(nvt_ipc::Qualidade::Qualidade);
    assert_eq!(n.tratar(req, c.t), Resposta::Ok);
    n
}

/// O único item travado, que não é de regra nenhuma de agora.
fn travado(itens: &[ItemMapa]) -> &ItemMapa {
    let v: Vec<_> = itens.iter().filter(|i| i.estado == E::Travado).collect();
    assert_eq!(v.len(), 1, "{itens:#?}");
    assert_eq!((v[0].alvo.as_str(), &v[0].regra), ("Wardogs", &None));
    assert_eq!(v[0].setting.as_deref(), Some("dlss_preset"));
    assert_eq!(v[0].antes.as_deref(), Some("modelo K"));
    v[0]
}

#[test]
fn trava_de_ajuste_que_saiu_do_plano_continua_travada() {
    let c = Cena::nova();
    let mut n = travado_e_fora_do_plano(&c);
    let p = mapa(&mut n, c.t);
    let i = travado(&p.itens);
    assert_eq!(i.nome_alvo, "WARDOGS");
    assert_eq!(i.depois, None, "o app não poria nada agora");
    assert!(i.motivo.as_deref().unwrap().contains("fora do plano"));
    // De novo no plano: só o item da regra.
    let _ = n.tratar(preferir(nvt_ipc::Qualidade::Equilibrado), c.t);
    let p = mapa(&mut n, c.t);
    assert_eq!(preset(&p).estado, E::Travado);
    let travados = p.itens.iter().filter(|i| i.estado == E::Travado);
    assert_eq!(travados.count(), 1);
    drop(n);
    // Jogo desinstalado.
    let d = c.d.clone();
    let mut n = Nucleo::novo_com_portao(
        Box::new(move || Ok(d.clone())),
        Box::new(Vec::new),
        Box::new(|| None),
        Some(c.dir.0.clone()),
        Config::default(),
        c.t,
        Portao::new(Processos::default()),
    )
    .unwrap();
    n.iniciar(c.t);
    travado(&mapa(&mut n, c.t).itens);
    // Perfil ilegível: vale o que a pessoa tinha quando travou.
    c.d.falhar_perfil(Some("Wardogs"));
    let p = mapa(&mut n, c.t);
    let motivo = travado(&p.itens).motivo.as_deref().unwrap();
    assert!(motivo.contains("sem conferir"), "{motivo}");
}

#[test]
fn sem_driver_as_travas_vem_do_estado_salvo() {
    let c = Cena::nova();
    drop(travado_e_fora_do_plano(&c));
    let antes = conteudo(&c.dir.0);
    let regras = nvt_core::ConjuntoRegras::embutido().unwrap();
    let estado = EstadoServico::carregar(Some(&c.dir.0));
    let parte = crate::nucleo::mapa_sem_driver(&estado, &c.dir.0, &regras, "sem NVAPI");
    let motivo = travado(&parte.itens).motivo.as_deref().unwrap();
    assert!(motivo.contains("sem conferir"), "{motivo}");
    assert_eq!(conteudo(&c.dir.0), antes);
}

#[test]
fn desfazer_adiado_por_jogo_vence_a_pausa_no_que_ainda_vale() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.p.0.lock().unwrap().push("wardogs.exe".into());
    // Sai do plano (preset) e muda de valor (vsync) com o jogo aberto.
    let req = Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::VSync,
        qualidade: nvt_ipc::Qualidade::Qualidade,
        limite_fps: None,
    };
    let _ = n.tratar(req, c.t);
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
    let p = mapa(&mut n, c.t);
    assert_eq!(p.cabecalho.estado.motivo_pausa, Some(MotivoPausa::Desfazer));
    for (setting, alvo, depois) in [
        ("dlss_preset", "Wardogs", "modelo E"),
        ("vsync", "global", "forçado desligado"),
        ("shader_cache", "global", "ligado"),
    ] {
        let mut v = p.itens.iter().filter(|i| {
            i.setting.as_deref() == Some(setting) && i.alvo == alvo && i.estado != E::NaoSeAplica
        });
        let i = v.next().unwrap();
        assert_eq!(v.next(), None);
        assert_eq!(i.estado, E::Aplicado, "{i:?}");
        assert_eq!(i.depois.as_deref(), Some(depois), "{i:?}");
        let motivo = i.motivo.as_deref().unwrap();
        assert!(motivo.contains("vai voltar ao valor de antes"), "{motivo}");
        assert!(motivo.contains("quando o jogo fechar"), "{motivo}");
    }
}

#[test]
fn mudanca_por_fora_com_jogo_aberto_tambem_espera_conferencia() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    c.p.0.lock().unwrap().push("wardogs.exe".into());
    let req = preferir(nvt_ipc::Qualidade::Qualidade);
    assert!(matches!(n.tratar(req, c.t), Resposta::Adiada { .. }));
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let p = mapa(&mut n, c.t);
    assert_eq!(vsync(&p).estado, E::Pendente);
    let motivo = vsync(&p).motivo.as_deref().unwrap();
    assert!(motivo.contains("mudou por fora"), "{motivo}");
    assert_eq!(preset(&p).estado, E::PendenteJogoAberto, "o resto espera");
}

// ── Aceites, F3-13 e contas ────────────────────────────────────────────────

fn agente(i: &mut Integracao, quem: &IdentidadeCliente, t: Instant) {
    let req = Requisicao::AgenteConsultar {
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
    };
    let r = i.usuario.as_mut().unwrap().tratar(quem, &req, t, 12);
    assert!(matches!(r, Some(Resposta::PlanoAgente(_))));
}

fn aceitar(i: &mut Integracao, quem: &IdentidadeCliente, regra: &str, t: Instant) {
    let req = Requisicao::DefinirAceiteExperimental {
        regra: regra.into(),
        aceito: true,
    };
    let r = i.usuario.as_mut().unwrap().tratar(quem, &req, t, 12);
    assert_eq!(r, Some(Resposta::Ok));
}

/// G-SYNC escolhido, 240 Hz com VRR ativo: a experimental do limite casa.
fn com_gsync<'a>(c: &Cena) -> Nucleo<'a, DriverFalso> {
    c.d.definir_exibicao(FonteFalsa::monitor(
        7,
        240_000,
        Some(VrrBruto {
            possivel: true,
            ativo: true,
        }),
    ));
    let mut n = c.iniciado();
    let req = Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::GSync,
        qualidade: nvt_ipc::Qualidade::Equilibrado,
        limite_fps: None,
    };
    assert_eq!(n.tratar(req, c.t), Resposta::Ok);
    n
}

#[test]
fn aceites_reais_e_outra_conta_nao_ve_os_alheios() {
    let c = Cena::nova();
    let mut n = com_gsync(&c);
    let (a, b) = (cliente("S-A", 1), cliente("S-B", 2));
    let mut i = integracao(Some(coordenador(&Memoria::default())), Some(a.clone()));
    let p = mapa_de(&mut n, &mut i, &a, c.t);
    let x = item(&p, GSYNC_LIMITE, "global", None);
    assert_eq!((x.estado, x.aceite), (E::SemAceite, Some(false)));
    assert_eq!(x.depois.as_deref(), Some("224 FPS"));

    // B aceita, mas só o console vale; A não fica sabendo.
    aceitar(&mut i, &b, GSYNC_LIMITE, c.t);
    aceitar(&mut i, &b, CAPTURA, c.t);
    agente(&mut i, &b, c.t);
    let pa = mapa_de(&mut n, &mut i, &a, c.t);
    let pb = mapa_de(&mut n, &mut i, &b, c.t);
    let (xa, xb) = (
        item(&pa, GSYNC_LIMITE, "global", None),
        item(&pb, GSYNC_LIMITE, "global", None),
    );
    assert_eq!((xa.estado, xa.aceite), (E::SemAceite, Some(false)));
    assert_eq!((xb.estado, xb.aceite), (E::SemAceite, Some(true)));
    assert!(xb.motivo.as_deref().unwrap().contains("console"));
    let captura = |p: &PaginaMapa| {
        let mut v = p.itens.iter();
        let i = v.find(|i| i.regra.as_deref() == Some(CAPTURA)).unwrap();
        (i.estado, i.aceite)
    };
    assert_eq!(captura(&pb), (E::Pendente, Some(true)));
    assert_eq!(captura(&pa), (E::NaoDisponivel, Some(false)));
    assert!(pb.cabecalho.estado.agente.presente);
    assert!(!pa.cabecalho.estado.agente.presente);
    assert!(pa.cabecalho.camadas[1].motivo.is_some());
    // Mesma conta em outra sessão: os aceites, sem os dados da sessão.
    let outra = mapa_de(&mut n, &mut i, &cliente("S-B", 9), c.t);
    assert_eq!(captura(&outra), (E::NaoDisponivel, Some(true)));
    assert!(!serde_json::to_string(&pa).unwrap().contains("S-B"));

    // Aceito pelo console: aplicado, e a marca de aceite é de quem pediu.
    aceitar(&mut i, &a, GSYNC_LIMITE, c.t);
    n.definir_aceites_drs([GSYNC_LIMITE.to_owned()].into());
    n.ciclo(c.t, "teste");
    let pa = mapa_de(&mut n, &mut i, &a, c.t);
    let xa = item(&pa, GSYNC_LIMITE, "global", None);
    assert_eq!((xa.estado, xa.aceite), (E::Aplicado, Some(true)));
}

#[test]
fn f3_13_so_o_console_ve_de_onde_vem() {
    let c = Cena::nova();
    c.d.adicionar_perfil_predefinido("R6", &["RainbowSix.exe"], &[]);
    let d = c.d.clone();
    let mut n = Nucleo::novo_com_portao(
        Box::new(move || Ok(d.clone())),
        Box::new(|| vec![JogoEntrada::new("Rainbow Six Siege", "RainbowSix.exe")]),
        Box::new(|| None),
        Some(c.dir.0.clone()),
        Config::default(),
        c.t,
        Portao::new(Processos::default()),
    )
    .unwrap();
    let base = nvt_core::BaseJogos::embutida().unwrap();
    let r6 = base.jogo("r6-siege").unwrap().id.clone();
    n.definir_limites_jogo([(r6, "jogo-limite-no-jogo-r6".to_owned())].into());
    n.iniciar(c.t);
    let a = cliente("S-A", 1);
    let mut i = integracao(None, Some(a.clone()));
    let do_limite = |p: PaginaMapa| {
        let mut v = p.itens.into_iter();
        v.find(|i| i.setting.as_deref() == Some("limite_fps") && i.alvo == "R6")
            .unwrap()
    };
    let x = do_limite(mapa_de(&mut n, &mut i, &a, c.t));
    assert_eq!(x.regra.as_deref(), Some("jogo-limite-no-jogo-r6"));
    assert_eq!(x.depois.as_deref(), Some("desligado"));
    assert!(matches!(x.estado, E::Aplicado | E::JaEstava), "{x:?}");
    let x = do_limite(mapa_de(&mut n, &mut i, &cliente("S-B", 2), c.t));
    assert_eq!(x.regra, None);
}

// ── Nenhuma gravação ───────────────────────────────────────────────────────

/// Pede o mapa três vezes e confere que nada mudou.
fn sem_efeito(c: &Cena, n: &mut Nucleo<'_, DriverFalso>, m: &Memoria) -> PaginaMapa {
    let mut i = integracao(Some(coordenador(m)), None);
    let quem = cliente("S-A", 1);
    agente(&mut i, &quem, c.t);
    let antes = (
        conteudo(&c.dir.0),
        c.efeitos(),
        n.agendamentos(),
        n.servico().clone(),
        n.engine().estado().clone(),
        n.engine().armazem().proveniencia().clone(),
        m.gravacoes.get(),
        m.json(),
    );
    let mut p = None;
    // Bem depois: se o pedido disparasse o que está vencido, apareceria.
    for t in [c.t, c.t + Duration::from_secs(7 * 3600)] {
        p = Some(mapa_de(n, &mut i, &quem, t));
    }
    let depois = (
        conteudo(&c.dir.0),
        c.efeitos(),
        n.agendamentos(),
        n.servico().clone(),
        n.engine().estado().clone(),
        n.engine().armazem().proveniencia().clone(),
        m.gravacoes.get(),
        m.json(),
    );
    assert!(antes == depois, "o mapa mudou algo");
    p.unwrap()
}

#[test]
fn nada_muda_com_o_diretorio_normal_ausente_e_corrompido() {
    let m = Memoria::default();
    let c = Cena::nova();
    let mut n = c.iniciado();
    let p = sem_efeito(&c, &mut n, &m);
    assert_eq!(vsync(&p).estado, E::Aplicado);

    // Corrompido depois de aberto: `ObterEstado` renomearia e regravaria.
    for arq in ["estado.json", "servico.json", "proveniencia.json"] {
        std::fs::write(c.dir.0.join(arq), "{").unwrap();
    }
    std::fs::write(c.dir.0.join("estado.anterior.json"), "lixo").unwrap();
    let antes = conteudo(&c.dir.0).unwrap();
    sem_efeito(&c, &mut n, &m);
    assert_eq!(conteudo(&c.dir.0).unwrap(), antes);

    // Apagado depois de aberto.
    std::fs::remove_dir_all(&c.dir.0).unwrap();
    sem_efeito(&c, &mut n, &m);
    assert!(!c.dir.0.exists(), "a pasta não pode ser recriada");
    // O mesmo pedido de sempre, que grava, é a prova do contraste.
    let _ = n.tratar(Requisicao::ObterEstado, c.t);
    assert!(c.dir.0.exists());
}

#[test]
fn nada_muda_com_desvio_pendencia_pausa_e_mudanca_por_fora() {
    let m = Memoria::default();
    let c = Cena::nova();
    c.p.0.lock().unwrap().push("wardogs.exe".into());
    let mut n = c.iniciado();
    sem_efeito(&c, &mut n, &m);
    c.p.0.lock().unwrap().clear();
    // Livre para gravar, com ação pendente: o mapa não a executa.
    sem_efeito(&c, &mut n, &m);
    n.ciclo(c.t, "teste");
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    assert!(n.notificar_mudanca_drs(c.t + Duration::from_secs(60)));
    // Mudança por fora ainda não tratada: nem trava, nem regrava, nem avisa.
    let p = sem_efeito(&c, &mut n, &m);
    assert_eq!(vsync(&p).estado, E::Pendente);
    assert_eq!(
        vsync(&p).motivo.as_deref(),
        Some("mudou por fora; o app vai conferir")
    );
    assert!(p.cabecalho.estado.alertas_deriva.is_empty());
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    sem_efeito(&c, &mut n, &m);
    let mut n = c.nucleo(Config {
        somente_leitura: true,
        ..Config::default()
    });
    n.iniciar(c.t);
    assert!(sem_efeito(&c, &mut n, &m).cabecalho.somente_leitura);
}

#[test]
fn sem_agente_e_sem_coordenador_dizem_o_motivo() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    let mut i = integracao(Some(coordenador(&Memoria::default())), None);
    for (p, motivo) in [
        (
            mapa_de(&mut n, &mut i, &cliente("S-A", 1), c.t),
            "agente não está rodando",
        ),
        (mapa(&mut n, c.t), "dados das contas"),
    ] {
        assert_eq!(p.cabecalho.camadas[0].motivo, None);
        for x in &p.cabecalho.camadas[1..] {
            assert!(x.motivo.as_deref().unwrap().contains(motivo));
        }
        let fora: Vec<_> = p
            .itens
            .iter()
            .filter(|i| i.camada != CamadaMapa::Driver)
            .collect();
        // 4 do Windows e 5 pares (regra, jogo) de arquivos.
        assert_eq!(fora.len(), 9);
        assert!(fora.iter().all(|i| i.estado == E::NaoDisponivel));
    }
}

#[test]
fn sem_driver_mostra_o_registro_sem_conferir_e_nao_grava() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    let _ = n.tratar(Requisicao::AplicarAgora, c.t);
    drop(n);
    let antes = conteudo(&c.dir.0);
    let regras = nvt_core::ConjuntoRegras::embutido().unwrap();
    let estado = EstadoServico::carregar(Some(&c.dir.0));
    let parte = crate::nucleo::mapa_sem_driver(&estado, &c.dir.0, &regras, "sem NVAPI");
    let i = Integracao::default();
    let p = pagina(i.mapa(&cliente("S-A", 1), 0, c.t, parte));
    assert_eq!(conteudo(&c.dir.0), antes);
    assert_eq!(p.cabecalho.camadas[0].motivo.as_deref(), Some("sem NVAPI"));
    let v = vsync(&p);
    assert_eq!(v.estado, E::NaoDisponivel);
    assert_eq!(v.depois.as_deref(), Some("forçado desligado"));
    assert!(v.motivo.as_deref().unwrap().contains("sem conferir"));
    assert_eq!(
        item(&p, "sincronismo-gsync", "global", None)
            .motivo
            .as_deref(),
        Some("sem NVAPI")
    );
    assert!(c.d.valor(&BASE, VSYNC) == Some(VSYNC_OFF));
    // Sem pasta: nada é criado.
    let vazia = DirTemp::novo("mapa-sem");
    let parte = crate::nucleo::mapa_sem_driver(&estado, &vazia.0, &regras, "sem NVAPI");
    assert!(parte.itens.iter().all(|i| i.depois.is_none()));
    assert!(!vazia.0.exists());
}

#[test]
fn pedido_direto_ao_nucleo_e_recusado_e_inicio_absurdo_tambem() {
    let c = Cena::nova();
    let mut n = c.iniciado();
    let r = n.tratar(Requisicao::ObterMapa { inicio: 0 }, c.t);
    assert!(matches!(r, Resposta::Erro { .. }));
    let absurdo = Requisicao::ObterMapa { inicio: u32::MAX };
    assert!(absurdo.validar().is_err());
}

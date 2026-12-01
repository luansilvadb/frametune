//! P24: jogo de exe desconhecido na primeira varredura, com o detector real
//! sobre uma pasta temporária e processos, relógio e driver falsos.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use nvt_detect::{DetectedGame, Launcher, ListaIndisponivel, ServicosSistema};
use nvt_engine::{DetectorJogos, DriverFalso, FonteProcessos, Processo};

use super::*;
use crate::laco::{Atendente, Atendimento, Integracao};
use crate::teste_util::{DirTemp, Memoria, cliente, coordenador};

const INDIE: &str = "Indie.exe";

#[derive(Clone, Default)]
struct Processos(Arc<Mutex<Option<Vec<&'static str>>>>);

impl Processos {
    fn abertos(&self, nomes: &[&'static str]) {
        *self.0.lock().unwrap() = Some(nomes.to_vec());
    }

    /// A lista de processos passa a não poder ser lida.
    fn falhar(&self) {
        *self.0.lock().unwrap() = None;
    }
}

impl FonteProcessos for Processos {
    fn processos(&self) -> Vec<Processo> {
        self.ler().unwrap_or_default()
    }

    fn ler(&self) -> Result<Vec<Processo>, ListaIndisponivel> {
        let lista = self.0.lock().unwrap();
        let nomes = lista.as_ref().ok_or(ListaIndisponivel { codigo: 0 })?;
        Ok(nomes.iter().map(|n| Processo::new(*n, 1, 0)).collect())
    }
}

/// Instantes (s desde `t0`) das varreduras feitas.
type Varreduras = Rc<RefCell<Vec<u64>>>;

struct Cenario {
    d: DriverFalso,
    estado: DirTemp,
    jogo: DirTemp,
    p: Processos,
    varreduras: Varreduras,
    relogio: Rc<Cell<u64>>,
    t0: Instant,
    jogos: Vec<DetectedGame>,
}

impl Cenario {
    fn novo() -> Self {
        Self::com(&[INDIE, "crashpad_handler.exe", "EpicWebHelper.exe"])
    }

    /// Um jogo só, com os exes dados na pasta.
    fn com(exes: &[&str]) -> Self {
        let d = DriverFalso::turing();
        d.definir_padrao(0x00A8_79CF, 0x6092_5292);
        let jogo = DirTemp::criado("confirmacao-jogo");
        let p = Processos::default();
        p.abertos(&[]);
        let c = Self {
            d,
            estado: DirTemp::novo("confirmacao"),
            jogos: vec![DetectedGame::new(Launcher::Riot, "Indie", &jogo.0)],
            jogo,
            p,
            varreduras: Varreduras::default(),
            relogio: Rc::default(),
            t0: Instant::now(),
        };
        c.arquivos(exes);
        c
    }

    fn arquivos(&self, nomes: &[&str]) {
        for n in nomes {
            let p = self.jogo.0.join(n);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"MZ").unwrap();
        }
    }

    /// Como [`Self::arquivos`], com o exe do tamanho dado.
    fn arquivo_de(&self, nome: &str, tamanho: usize) {
        self.arquivos(&[nome]);
        fs::write(self.jogo.0.join(nome), vec![0; tamanho]).unwrap();
    }

    /// O jogo vem do launcher, com o exe indicado.
    fn indicado(&mut self, launcher: Launcher, exe: &str) {
        self.jogos[0].launcher = launcher;
        self.jogos[0].exe_indicado = Some(self.jogo.0.join(exe));
    }

    /// Subpasta que ninguém mais consegue listar até soltar o retorno.
    fn ilegivel(&self) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        let pasta = self.jogo.0.join("ilegivel");
        fs::create_dir_all(&pasta).unwrap();
        fs::OpenOptions::new()
            .access_mode(1) // FILE_LIST_DIRECTORY
            .share_mode(0)
            .custom_flags(0x0200_0000) // FILE_FLAG_BACKUP_SEMANTICS
            .open(pasta)
            .unwrap()
    }

    /// Serviço recém-iniciado: detector sem memória.
    fn nucleo(&self) -> Nucleo<'static, DriverFalso> {
        let detector = Rc::new(RefCell::new(DetectorJogos::embutido()));
        let (p, det) = (self.p.clone(), detector.clone());
        let jogos = self.jogos.clone();
        let d = self.d.clone();
        let (v, r) = (self.varreduras.clone(), self.relogio.clone());
        Nucleo::novo_com_portao(
            Box::new(move || Ok(d.clone())),
            Box::new(move || {
                v.borrow_mut().push(r.get());
                let servicos = ServicosSistema::default();
                (det.borrow_mut())
                    .detectar_jogos_local(&jogos, &[], &servicos, &p)
                    .jogos
            }),
            Box::new(|| None),
            Some(self.estado.0.clone()),
            Config::default(),
            self.t0,
            Portao::new(self.p.clone()),
        )
        .unwrap()
        .com_vigilancia(Box::new(move || detector.borrow().vigilancia().clone()))
    }

    fn em(&self, s: u64) -> Instant {
        self.relogio.set(s);
        self.t0 + Duration::from_secs(s)
    }

    /// Um `tick` por segundo em `de..=ate`.
    fn correr(&self, n: &mut Nucleo<'_, DriverFalso>, de: u64, ate: u64) {
        for s in de..=ate {
            n.tick(self.em(s));
        }
    }

    fn escritas(&self) -> (usize, usize) {
        (self.d.gravacoes(), self.d.salvamentos())
    }

    /// Já gravado numa execução anterior do serviço, com o jogo fechado.
    fn ja_aplicado(&self) {
        let mut n = self.nucleo();
        n.iniciar(self.em(0));
        self.correr(&mut n, 1, 20);
        assert!(self.d.gravacoes() > 0);
        self.varreduras.borrow_mut().clear();
    }
}

fn adiamento(r: Resposta) -> Option<nvt_ipc::Adiamento> {
    match r {
        Resposta::Plano(p) => p.adiada,
        Resposta::Restauracao { adiada, .. } => adiada,
        Resposta::Estado(e) => e.adiamento,
        outra => panic!("{outra:?}"),
    }
}

// ── Caso comum ─────────────────────────────────────────────────────────────

#[test]
fn jogo_fechado_e_identificado_e_gravado_na_primeira_varredura() {
    let c = Cenario::novo();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    assert_eq!(n.jogos()[0].exe, INDIE);
    assert!(c.d.gravacoes() > 0);
    assert!(n.pendente().is_none());
    let g = c.escritas();
    c.correr(&mut n, 1, 3600);
    assert_eq!(c.escritas(), g);
    assert_eq!(*c.varreduras.borrow(), [0]);
}

#[test]
fn jogo_ja_aberto_no_inicio_bloqueia_ate_fechar_e_so_entao_grava() {
    let c = Cenario::novo();
    // Com o auxiliar, que continua depois de fechar o jogo.
    c.p.abertos(&[INDIE, "EpicWebHelper.exe", "crashpad_handler.exe"]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    assert!(!n.portao.retido(), "vigiado, não retido");
    c.correr(&mut n, 1, 3 * 3600);
    assert_eq!(c.escritas(), (0, 0), "gravou com o jogo aberto");
    assert_eq!(*c.varreduras.borrow(), [0], "não varre com ele aberto");
    let a = adiamento(n.tratar(Requisicao::ObterEstado, c.em(10_800))).unwrap();
    assert_eq!(a.processos, ["indie.exe"], "descoberto só pelo disco");
    assert!(n.processos_vigiados().contains("indie.exe"), "agente");

    c.p.abertos(&["EpicWebHelper.exe", "crashpad_handler.exe"]);
    c.correr(&mut n, 10_801, 10_820);
    assert!(c.d.gravacoes() > 0, "grava com só o auxiliar aberto");
    c.p.abertos(&[]);
    c.correr(&mut n, 10_821, 11_000);
    assert_eq!(n.jogos()[0].exe, INDIE, "identificado sem esperar 6 h");
}

#[test]
fn homonimos_sempre_abertos_nao_bloqueiam_gravar_nem_desfazer() {
    const HOMONIMOS: &[&str] = &[
        "node.exe",
        "QtWebEngineProcess.exe",
        "LeagueClient.exe",
        "vgtray.exe",
        "steam.exe",
        "wallpaper64.exe",
        "crashpad_handler.exe",
    ];
    let c = Cenario::novo();
    c.arquivos(HOMONIMOS);
    c.p.abertos(HOMONIMOS);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    assert!(c.d.gravacoes() > 0, "grava normalmente");
    assert!(!n.portao.retido());
    assert!(adiamento(n.tratar(Requisicao::RestaurarOriginal, c.em(1))).is_none());
    assert!(n.servico().restauracao_pendente_desde_unix.is_none());
    let g = c.escritas();
    c.correr(&mut n, 2, 24 * 3600);
    assert_eq!(c.escritas(), g);
    // Sem laço: a confirmação espaça até o intervalo da varredura.
    let v = c.varreduras.borrow().clone();
    assert!(v.len() < 18, "{v:?}");
    c.p.abertos(&[INDIE, "node.exe"]);
    n.tratar(Requisicao::AplicarAgora, c.em(24 * 3600 + 1));
    assert_eq!(c.escritas(), g, "o jogo aberto continua bloqueando");
}

#[test]
fn partida_de_lol_bloqueia_e_o_cliente_nao() {
    let c = Cenario::com(&[r"Game\League of Legends.exe", "LeagueClient.exe"]);
    c.p.abertos(&["LeagueClient.exe", "League of Legends.exe"]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 3600);
    assert_eq!(c.escritas(), (0, 0));
    c.p.abertos(&["LeagueClient.exe"]);
    c.correr(&mut n, 3601, 3640);
    assert!(c.d.gravacoes() > 0);
    let g = c.escritas();
    c.p.abertos(&["LeagueClient.exe", "League of Legends.exe"]);
    n.tratar(Requisicao::RestaurarOriginal, c.em(3700));
    assert_eq!(c.escritas(), g);
}

#[test]
fn crash_bandicoot_aberto_nao_grava() {
    const NSANE: &str = "CrashBandicootNSaneTrilogy.exe";
    const CRASH4: &str = "CrashBandicoot4-Win64-Shipping.exe";
    for (caminho, exe) in [
        (NSANE.to_owned(), NSANE),
        (format!(r"Crash4\Binaries\Win64\{CRASH4}"), CRASH4),
    ] {
        // Aberto no início e aberto depois de lido com ele fechado.
        for depois in [false, true] {
            let c = Cenario::com(&[&caminho, "crashpad_handler.exe"]);
            let mut n = c.nucleo();
            if depois {
                n.iniciar(c.em(0));
            }
            let g = c.escritas();
            c.p.abertos(&[exe]);
            if !depois {
                n.iniciar(c.em(0));
            }
            n.tratar(Requisicao::RestaurarOriginal, c.em(1));
            c.correr(&mut n, 2, 600);
            assert_eq!(c.escritas(), g, "{exe} {depois}");
        }
    }
}

#[test]
fn launcher_que_fecha_com_o_jogo_aberto_nao_abre_o_portao() {
    const FORTE: &str = "Jogo-Win64-Shipping.exe";
    for (caminho, exe) in [
        (format!(r"Jogo\Binaries\Win64\{FORTE}"), FORTE),
        (INDIE.to_owned(), INDIE),
    ] {
        let mut c = Cenario::com(&[&caminho, "JogoLauncher.exe"]);
        c.jogos[0].launcher = Launcher::Epic;
        c.jogos[0].exe_indicado = Some(c.jogo.0.join("JogoLauncher.exe"));
        c.p.abertos(&["JogoLauncher.exe"]);
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        c.correr(&mut n, 1, 900);
        assert_eq!(*c.varreduras.borrow(), [0], "a pasta dele não é tocada");
        c.p.abertos(&[exe]);
        c.correr(&mut n, 901, 1800);
        assert_eq!(c.escritas(), (0, 0));
        c.p.abertos(&[]);
        c.correr(&mut n, 1801, 1840);
        let g = c.escritas();
        assert!(g.0 > 0);
        assert!(n.vigilancia.indefinidos.is_empty());
        // Identificado pelo launcher, o jogo continua vigiado.
        c.p.abertos(&[exe]);
        n.tratar(Requisicao::RestaurarOriginal, c.em(1841));
        c.correr(&mut n, 1842, 2000);
        assert_eq!(c.escritas(), g);
    }
}

/// Um exe da pasta fecha no instante em que o jogo, de outro nome, abre.
#[test]
fn troca_de_processo_do_jogo_nao_abre_o_portao() {
    let c = Cenario::com(&[INDIE, "Menu.exe"]);
    c.p.abertos(&["Menu.exe"]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 900);
    c.p.abertos(&[INDIE]);
    c.correr(&mut n, 901, 1800);
    assert_eq!(c.escritas(), (0, 0));
    c.p.abertos(&[]);
    c.correr(&mut n, 1801, 1820);
    assert!(c.d.gravacoes() > 0);
}

// ── Outros programas da pasta, abertos por horas ────────────────────────────

const AMOSTRA: &[&str] = &[
    "ffmpeg.exe",
    "7z.exe",
    "7za.exe",
    "curl.exe",
    "cmd.exe",
    "powershell.exe",
    "dotnet.exe",
    "git.exe",
    "chrome.exe",
    "notepad.exe",
    "dosbox.exe",
    "Updater.exe",
    "Launcher.exe",
    "Editor.exe",
    "Server.exe",
    "Benchmark.exe",
    "ModKit.exe",
    "BepInEx.Patcher.exe",
    "bootstrapper.exe",
    "gjagent.exe",
    "winrtutil64.exe",
    "cefclient.exe",
    "ZFGameBrowser.exe",
    "PresentMon.exe",
    "CrashHandler.exe",
    "ui32.exe",
    "vrserver.exe",
    "vc_redist.x64.exe",
    "python.exe",
    "java.exe",
];

/// Sem launcher que indique o exe, e com.
const ORIGENS: [Option<Launcher>; 3] = [None, Some(Launcher::Epic), Some(Launcher::Gog)];

/// Um jogo nativo com os programas dados na mesma pasta.
fn nativo(programas: &[&str], origem: Option<Launcher>) -> Cenario {
    // Todos do mesmo tamanho: o desempate não favorece o programa.
    let mut c = Cenario::com(programas);
    c.arquivos(&[INDIE]);
    if let Some(l) = origem {
        c.indicado(l, INDIE);
    }
    c
}

/// Oito horas, um `tick` a cada 10 s.
fn oito_horas(c: &Cenario, n: &mut Nucleo<'_, DriverFalso>, de: u64) -> u64 {
    let ate = de + 8 * 3600;
    for s in (de..=ate).step_by(10) {
        n.tick(c.em(s));
    }
    ate
}

/// Cada programa sozinho e todos juntos.
fn para_cada_amostra(f: impl Fn(&Cenario, &[&'static str], &str)) {
    assert_eq!(AMOSTRA.len(), 30);
    let sozinhos = AMOSTRA.chunks(1);
    for programas in sozinhos.chain([AMOSTRA]) {
        for origem in ORIGENS {
            let c = nativo(programas, origem);
            f(&c, programas, &format!("{programas:?} {origem:?}"));
        }
    }
}

#[test]
fn programa_da_pasta_aberto_por_horas_nao_prende_nada() {
    para_cada_amostra(|c, programas, qual| {
        c.p.abertos(programas);
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        assert!(!n.portao.retido(), "{qual}");
        let ate = oito_horas(c, &mut n, 1);
        assert!(c.d.gravacoes() > 0, "{qual}");
        assert!(n.pendente().is_none(), "{qual}");
        // Com ele fechado o jogo é identificado; reaberto, segue sem prender.
        c.p.abertos(&[]);
        n.tratar(Requisicao::ReescanearJogos, c.em(ate + 1));
        assert_eq!(n.jogos()[0].exe, INDIE, "{qual}");
        c.p.abertos(programas);
        n.tratar(Requisicao::ReescanearJogos, c.em(ate + 2));
        let r = n.tratar(Requisicao::RestaurarOriginal, c.em(ate + 3));
        assert!(adiamento(r).is_none(), "{qual}");
    });
}

#[test]
fn desfazer_pendente_conclui_com_programa_da_pasta_aberto() {
    para_cada_amostra(|c, programas, qual| {
        c.ja_aplicado();
        let abertos = [&[INDIE][..], programas].concat();
        for reinicia in [false, true] {
            c.p.abertos(&abertos);
            let mut n = c.nucleo();
            n.iniciar(c.em(0));
            let r = n.tratar(Requisicao::RestaurarOriginal, c.em(1));
            assert!(adiamento(r).is_some(), "{qual}");
            c.correr(&mut n, 2, 60);
            if reinicia {
                drop(n);
                n = c.nucleo();
                n.iniciar(c.em(0));
            }
            assert!(n.servico().restauracao_pendente_desde_unix.is_some());
            c.p.abertos(programas);
            c.correr(&mut n, 61, 200);
            let s = n.servico().restauracao_pendente_desde_unix;
            assert!(s.is_none(), "{qual}");
            assert!(n.pendente().is_none(), "{qual}");
            n.tratar(Requisicao::AplicarAgora, c.em(201));
        }
    });
}

#[test]
fn jogo_aberto_com_programa_da_pasta_nunca_grava() {
    para_cada_amostra(|c, programas, qual| {
        for com in [true, false] {
            let abertos = [&[INDIE][..], if com { programas } else { &[] }].concat();
            c.p.abertos(&abertos);
            let mut n = c.nucleo();
            n.iniciar(c.em(0));
            n.tratar(Requisicao::AplicarAgora, c.em(1));
            oito_horas(c, &mut n, 2);
            assert_eq!(c.escritas(), (0, 0), "{qual}");
        }
        // Identificado com ele fechado, aberto depois.
        c.p.abertos(&[]);
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        let g = c.escritas();
        assert!(g.0 > 0);
        c.p.abertos(&[&[INDIE][..], programas].concat());
        n.tratar(Requisicao::RestaurarOriginal, c.em(1));
        oito_horas(c, &mut n, 2);
        assert_eq!(c.escritas(), g, "{qual}");
    });
}

#[test]
fn pasta_so_com_excluidos_nao_trava() {
    const SO: &[&str] = &[
        "node.exe",
        "crashpad_handler.exe",
        "setup.exe",
        "EpicGamesLauncher.exe",
    ];
    // Abertos desde o início ou só depois de lida.
    for depois in [false, true] {
        let c = Cenario::com(SO);
        c.p.abertos(if depois { &[] } else { SO });
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        c.p.abertos(SO);
        oito_horas(&c, &mut n, 1);
        assert!(c.d.gravacoes() > 0);
        let r = n.tratar(Requisicao::RestaurarOriginal, c.em(9 * 3600));
        assert!(adiamento(r).is_none(), "{depois}");
    }
}

#[test]
fn jogo_de_runtime_aberto_nao_grava() {
    // (pasta, exe do processo, exe indicado)
    let javaw = r"jre\bin\javaw.exe";
    type Caso<'a> = (&'a [(&'a str, usize)], &'static str, Option<&'a str>);
    let casos: &[Caso] = &[
        (&[(javaw, 9), ("keytool.exe", 2)], "javaw.exe", None),
        (&[(javaw, 90), ("Jogo.exe", 9)], "javaw.exe", None),
        (&[(javaw, 90), ("Jogo.exe", 9)], "Jogo.exe", None),
        (&[(javaw, 9), ("Jogo.exe", 90)], "javaw.exe", Some(javaw)),
        (&[("dosbox.exe", 90), ("Jogo.exe", 9)], "Jogo.exe", None),
        (&[("python.exe", 9), ("node.exe", 90)], "python.exe", None),
        (
            &[("dotnet.exe", 9), ("busybox64.exe", 90)],
            "dotnet.exe",
            None,
        ),
    ];
    for (arquivos, exe, indicado) in casos {
        for depois in [false, true] {
            let mut c = Cenario::com(&[]);
            for (nome, tamanho) in *arquivos {
                c.arquivo_de(nome, *tamanho);
            }
            if let Some(i) = indicado {
                c.indicado(Launcher::Epic, i);
            }
            let mut n = c.nucleo();
            if depois {
                n.iniciar(c.em(0));
            }
            let g = c.escritas();
            c.p.abertos(&[exe]);
            if !depois {
                n.iniciar(c.em(0));
            }
            let pedido = if depois {
                Requisicao::RestaurarOriginal
            } else {
                Requisicao::AplicarAgora
            };
            n.tratar(pedido, c.em(1));
            c.correr(&mut n, 2, 600);
            assert_eq!(c.escritas(), g, "{arquivos:?} {exe} {depois}");
            c.p.abertos(&[]);
            c.correr(&mut n, 601, 700);
            assert_ne!(c.escritas(), g, "{arquivos:?} {exe} {depois}");
        }
    }
}

// ── Pasta ainda não listada: retém, com prazo ──────────────────────────────

#[test]
fn listagem_incompleta_espera_no_maximo_o_teto_e_nao_vira_laco() {
    let c = Cenario::com(&[]);
    let _exclusivo = c.ilegivel();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 154);
    assert_eq!(c.escritas(), (0, 0));
    n.tick(c.em(155));
    assert!(c.d.gravacoes() > 0, "esgotou sem exe listado aberto: grava");
    let g = c.escritas();
    c.correr(&mut n, 156, 24 * 3600);
    assert_eq!(c.escritas(), g);
    let v = c.varreduras.borrow().clone();
    assert_eq!(v[..7], [0, 5, 15, 35, 75, 155, 315], "{v:?}");
    assert!(v.len() < 18, "{v:?}");
    // Procurar de novo não reabre a espera.
    n.tratar(Requisicao::ReescanearJogos, c.em(24 * 3600));
    assert!(!n.portao.retido());
}

#[test]
fn listagem_que_se_completa_libera_na_varredura_seguinte() {
    let c = Cenario::novo();
    let exclusivo = c.ilegivel();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    let a = adiamento(n.tratar(Requisicao::AplicarAgora, c.em(1))).expect("pendente");
    assert!(a.lista_indisponivel && a.processos.is_empty());
    assert_eq!(a.acao, nvt_ipc::AcaoAdiada::AplicarPlano);
    drop(exclusivo);
    c.correr(&mut n, 1, 5);
    assert_eq!(n.jogos()[0].exe, INDIE);
    assert!(c.d.gravacoes() > 0);
    assert!(n.pendente().is_none());
    c.correr(&mut n, 6, 3600);
    assert_eq!(*c.varreduras.borrow(), [0, 5]);
}

#[test]
fn listagem_incompleta_com_exe_listado_aberto_nunca_grava() {
    let c = Cenario::novo();
    let _exclusivo = c.ilegivel();
    c.p.abertos(&[INDIE]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 3 * 3600);
    assert_eq!(c.escritas(), (0, 0));
    assert_eq!(*c.varreduras.borrow(), [0]);
    c.p.abertos(&["crashpad_handler.exe"]);
    c.correr(&mut n, 3 * 3600 + 1, 3 * 3600 + 200);
    assert!(c.d.gravacoes() > 0, "com ele fechado, dentro do teto");
    let g = c.escritas();
    // Depois de solta, o que já foi listado continua vigiado.
    c.p.abertos(&[INDIE]);
    n.tratar(Requisicao::RestaurarOriginal, c.em(4 * 3600));
    c.correr(&mut n, 4 * 3600 + 1, 5 * 3600);
    assert_eq!(c.escritas(), g);
}

#[test]
fn lista_de_processos_falhando_por_uma_hora_nao_grava_nem_gasta_a_espera() {
    let c = Cenario::novo();
    c.p.falhar();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    for s in 1..=3600 {
        n.tick(c.em(s));
        assert!(n.portao.retido());
    }
    n.tratar(Requisicao::ReescanearJogos, c.em(3600));
    assert!(n.portao.retido());
    assert_eq!(n.confirmacoes, 0);
    assert_eq!(c.escritas(), (0, 0));
    // Volta com o jogo aberto.
    c.p.abertos(&[INDIE]);
    c.correr(&mut n, 3601, 3 * 3600);
    assert_eq!(c.escritas(), (0, 0));
    c.p.abertos(&[]);
    c.correr(&mut n, 3 * 3600 + 1, 3 * 3600 + 20);
    assert!(c.d.gravacoes() > 0);
    assert_eq!(n.jogos()[0].exe, INDIE);
}

#[test]
fn outro_jogo_vigiado_aberto_por_horas_nao_gasta_tentativas_nem_varre() {
    let c = Cenario::novo();
    c.p.abertos(&["cs2.exe"]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 5 * 3600);
    assert_eq!(*c.varreduras.borrow(), [0]);
    assert_eq!(c.escritas(), (0, 0));
    // O vigiado fecha com o desconhecido aberto: continua sem gravar.
    c.p.abertos(&[INDIE]);
    c.correr(&mut n, 5 * 3600 + 1, 5 * 3600 + 900);
    assert_eq!(c.escritas(), (0, 0));
    c.p.abertos(&[]);
    c.correr(&mut n, 5 * 3600 + 901, 5 * 3600 + 920);
    assert!(c.d.gravacoes() > 0);
}

#[test]
fn suspensao_de_oito_horas_gera_uma_varredura() {
    for retido in [false, true] {
        let c = Cenario::novo();
        let _exclusivo = retido.then(|| c.ilegivel());
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        n.tick(c.em(1));
        n.tick(c.em(8 * 3600));
        n.tick(c.em(8 * 3600 + 1));
        assert_eq!(*c.varreduras.borrow(), [0, 8 * 3600]);
    }
}

#[test]
fn pasta_sumida_ou_sem_exe_nao_espera() {
    for sumir in [true, false] {
        let c = Cenario::com(&[]);
        if sumir {
            fs::remove_dir(&c.jogo.0).unwrap();
        }
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        assert!(c.d.gravacoes() > 0);
        c.correr(&mut n, 1, 3600);
        assert_eq!(*c.varreduras.borrow(), [0]);
    }
}

/// Comando de console: uma varredura só, sem espera que o prenda.
#[test]
fn console_so_e_bloqueado_pelo_exe_listado_aberto() {
    for (aberto, grava) in [(false, true), (true, false)] {
        let c = Cenario::novo();
        let _exclusivo = c.ilegivel();
        c.p.abertos(if aberto { &[INDIE] } else { &[] });
        let mut n = c.nucleo();
        n.uma_varredura = true;
        n.iniciar(c.em(0));
        assert_eq!(c.d.gravacoes() > 0, grava);
    }
}

// ── Pedidos explícitos ─────────────────────────────────────────────────────

#[test]
fn desfazer_com_o_jogo_aberto_no_reinicio_espera_e_retoma_sozinho() {
    let c = Cenario::novo();
    c.ja_aplicado();
    let antes = c.escritas();
    c.p.abertos(&[INDIE]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    let a = adiamento(n.tratar(Requisicao::RestaurarOriginal, c.em(1))).expect("pendente");
    assert_eq!(a.processos, ["indie.exe"]);
    c.correr(&mut n, 2, 1800);
    assert_eq!(c.escritas(), antes, "restaurou com o jogo aberto");
    drop(n);

    // O serviço reinicia com a restauração pendente e o jogo ainda aberto.
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 1800);
    assert_eq!(c.escritas(), antes);
    assert!(n.servico().restauracao_pendente_desde_unix.is_some());
    c.p.abertos(&[]);
    c.correr(&mut n, 1801, 1820);
    assert!(c.escritas() > antes);
    assert!(n.servico().restauracao_pendente_desde_unix.is_none());
    assert!(n.pendente().is_none());
}

#[test]
fn religar_com_o_jogo_aberto_no_reinicio_espera_e_retoma_sozinho() {
    let c = Cenario::novo();
    c.ja_aplicado();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 5);
    assert!(adiamento(n.tratar(Requisicao::RestaurarOriginal, c.em(6))).is_none());
    drop(n);
    let antes = c.escritas();
    c.p.abertos(&[INDIE]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    assert!(adiamento(n.tratar(Requisicao::AplicarAgora, c.em(1))).is_some());
    c.correr(&mut n, 2, 600);
    assert_eq!(c.escritas(), antes);
    c.p.abertos(&[]);
    c.correr(&mut n, 601, 620);
    assert!(c.escritas() > antes);
    assert!(n.pendente().is_none());
}

/// A autonomia pausada não grava ao soltar o portão.
#[test]
fn pausado_continua_sem_gravar_depois_da_confirmacao() {
    let c = Cenario::novo();
    c.ja_aplicado();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 5);
    n.tratar(Requisicao::RestaurarOriginal, c.em(6));
    let antes = c.escritas();
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 3600);
    assert_eq!(c.escritas(), antes);
}

/// A conferência da migração é definitiva: espera a lista de jogos completa, no
/// máximo pelo prazo da confirmação.
#[test]
fn migracao_da_v050_so_e_concluida_com_os_jogos_identificados() {
    let migrar = |c: &Cenario| {
        c.ja_aplicado();
        let v050 = r#"{"autonomia_pausada":false,"pausada_em_unix":null,"ultima_aplicacao":null}"#;
        fs::write(c.estado.0.join(ARQ_SERVICO), v050).unwrap();
    };
    // Jogo aberto: só depois que fecha.
    let c = Cenario::novo();
    migrar(&c);
    c.p.abertos(&[INDIE]);
    let mut n = c.nucleo();
    n.iniciar(c.em(0));
    c.correr(&mut n, 1, 3600);
    n.tratar(Requisicao::AplicarAgora, c.em(3600));
    assert!(n.engine().legado_a_conferir(), "conferida sem o jogo");
    c.p.abertos(&[]);
    c.correr(&mut n, 3601, 3620);
    assert!(!n.engine().legado_a_conferir());

    // Listagem incompleta e auxiliar permanente: até o teto (e o ciclo seguinte).
    for parcial in [true, false] {
        let c = Cenario::novo();
        migrar(&c);
        let _exclusivo = parcial.then(|| c.ilegivel());
        if !parcial {
            c.p.abertos(&["crashpad_handler.exe"]);
        }
        let mut n = c.nucleo();
        n.iniciar(c.em(0));
        c.correr(&mut n, 1, 154);
        n.tratar(Requisicao::ObterEstado, c.em(154));
        assert!(n.engine().legado_a_conferir());
        c.correr(&mut n, 155, 160);
        n.tratar(Requisicao::ObterEstado, c.em(160));
        assert!(!n.engine().legado_a_conferir(), "{parcial}");
    }
}

// ── Outros usuários do portão ──────────────────────────────────────────────

#[test]
fn agente_nao_recebe_tarefa_enquanto_a_lista_esta_incompleta() {
    let c = Cenario::novo();
    let exclusivo = c.ilegivel();
    let mut n = c.nucleo();
    let mut i = Integracao::default();
    i.usuario = Some(coordenador(&Memoria::default()));
    n.iniciar(c.em(0));
    let quem = cliente("S-1-5-21-1", 1);
    let consulta = Requisicao::AgenteConsultar {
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
    let mut at = Atendimento {
        nucleo: &mut n,
        integracao: &mut i,
    };
    // A consulta registra a sessão, sem devolver plano.
    let r = at.tratar(quem.clone(), consulta.clone(), c.em(1));
    assert!(
        matches!(
            r,
            Resposta::Erro {
                codigo: CodigoErro::Ocupado,
                ..
            }
        ),
        "{r:?}"
    );
    let aceite = Requisicao::DefinirAceiteExperimental {
        regra: "windows-captura-historica-off".into(),
        aceito: true,
    };
    assert_eq!(at.tratar(quem.clone(), aceite, c.em(1)), Resposta::Ok);
    let r = at.tratar(quem.clone(), consulta.clone(), c.em(2));
    assert!(matches!(r, Resposta::Erro { .. }), "{r:?}");
    drop(exclusivo);
    at.tick(c.em(5));
    let Resposta::PlanoAgente(plano) = at.tratar(quem, consulta, c.em(6)) else {
        panic!("plano esperado");
    };
    assert!(plano.tarefa.is_some(), "a tarefa não se perde");
    assert!(plano.processos_vigiados.contains(INDIE));
}

#[test]
fn atualizador_espera_a_confirmacao_pelo_mesmo_portao() {
    use nvt_atualizacao::MotivoAdiamento;
    let c = Cenario::novo();
    let portao = Portao::new(c.p.clone());
    let exclusao = Arc::new(crate::laco::Exclusao::default());
    let f = crate::laco::portao_atualizacao(
        portao.clone(),
        Arc::default(),
        exclusao.clone(),
        Arc::default(),
    );
    portao.reter(true);
    assert_eq!(f(), Err(MotivoAdiamento::ListaIndisponivel));
    assert!(!exclusao.instalacao_reservada());
    c.p.abertos(&[INDIE]);
    portao.vigiar_candidatos(["indie.exe"]);
    portao.reter(false);
    assert_eq!(f(), Err(MotivoAdiamento::JogoAberto));
    c.p.abertos(&[]);
    assert_eq!(f(), Ok(()));
}

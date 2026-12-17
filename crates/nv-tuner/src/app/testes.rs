//! Testes do app sobre uma máquina falsa: com e sem placa NVIDIA.

use std::cell::{Cell, RefCell};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use nvt_drs::{FaixaDinamica, ProfileRef};

use super::{App, Recusa, aplicar_na_vez};
use crate::deteccao::processador::Processador;
use crate::deteccao::smbios::{self, Smbios, exemplos};
use crate::exclusao::{self, Nomes};
use crate::motor::ambiente::testes::{BootFalso, EnergiaFalsa};
use crate::motor::energia::{ALTO_DESEMPENHO, EQUILIBRADO, Fonte, Indice};
use crate::motor::falso::DriverFalso;
use crate::motor::sistema::Sistema;
use crate::motor::sistema::testes::SistemaFalso;
use crate::motor::tela::{LeituraTela, Tela};
use crate::motor::varredura::{JogoEntrada, Varredura};
use crate::motor::{Estado, Maquina, Resultado};
use crate::nucleo::catalogo::{CHAVE_HAGS, Raiz, VALOR_HAGS};
use crate::nucleo::{BaseJogos, EstadoHags};

/// Tela em 144 Hz no máximo; guarda a taxa atual.
struct TelaFalsa(Rc<Cell<u32>>);

impl Tela for TelaFalsa {
    fn ler(&self) -> Option<LeituraTela> {
        Some(LeituraTela {
            display_id: 7,
            refresh_hz: self.0.get(),
            refresh_max_hz: 144,
            rgb: true,
            faixa: Some(FaixaDinamica::Completa),
        })
    }

    fn gravar_refresh(&mut self, hz: u32) -> Result<(), String> {
        self.0.set(hz);
        Ok(())
    }

    fn gravar_faixa(&mut self, _: u32, _: FaixaDinamica) -> Result<(), String> {
        Ok(())
    }
}

struct MaquinaFalsa {
    placa: Result<bool, String>,
    /// `None` = a NVAPI não abre.
    driver: Option<DriverFalso>,
    /// A leitura do HAGS que não passa pelo driver.
    hags_sem_nvidia: EstadoHags,
    /// Taxa da tela agora, em Hz.
    hz: Rc<Cell<u32>>,
    processador: Option<Processador>,
    smbios: Option<Smbios>,
    energia: Rc<RefCell<EnergiaFalsa>>,
    boot: Rc<RefCell<BootFalso>>,
}

impl MaquinaFalsa {
    fn maquina(placa: Result<bool, String>, driver: Option<DriverFalso>) -> Self {
        Self {
            placa,
            driver,
            hags_sem_nvidia: EstadoHags::Desligado,
            hz: Rc::new(Cell::new(60)),
            processador: None,
            smbios: None,
            energia: Rc::default(),
            boot: Rc::default(),
        }
    }

    fn sem_nvidia() -> Self {
        Self::maquina(Ok(false), None)
    }

    fn com_nvidia() -> Self {
        let d = DriverFalso::turing();
        d.definir_hags(EstadoHags::Desligado);
        Self::maquina(Ok(true), Some(d))
    }

    fn driver_falso(&self) -> &DriverFalso {
        self.driver.as_ref().expect("máquina com driver")
    }
}

impl Maquina for MaquinaFalsa {
    type Driver<'a> = DriverFalso;
    type Tela<'a> = TelaFalsa;
    type Energia = Rc<RefCell<EnergiaFalsa>>;
    type Boot = Rc<RefCell<BootFalso>>;

    fn varrer(&self, _: &BaseJogos) -> Varredura {
        Varredura {
            jogos: vec![JogoEntrada::new("Counter-Strike 2", "cs2.exe")],
            ..Varredura::default()
        }
    }

    fn jogos_abertos(&self, _: &BaseJogos, _: &[JogoEntrada]) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    fn driver(&self) -> Result<DriverFalso, String> {
        self.driver.clone().ok_or_else(|| "NVAPI falhou".into())
    }

    fn tela(&self) -> Option<TelaFalsa> {
        self.driver.as_ref().map(|_| TelaFalsa(self.hz.clone()))
    }

    fn placa_nvidia(&self) -> Result<bool, String> {
        self.placa.clone()
    }

    fn hags_sem_nvidia(&self) -> EstadoHags {
        self.hags_sem_nvidia
    }

    fn processador(&self) -> Option<Processador> {
        self.processador.clone()
    }

    fn smbios(&self) -> Option<Smbios> {
        self.smbios.clone()
    }

    fn energia(&self) -> Self::Energia {
        self.energia.clone()
    }

    fn boot(&self) -> Self::Boot {
        self.boot.clone()
    }
}

/// App com estado novo numa pasta temporária (uma por teste), apagada no fim,
/// também quando o teste falha.
struct AppTeste(App);

impl Deref for AppTeste {
    type Target = App;

    fn deref(&self) -> &App {
        &self.0
    }
}

impl DerefMut for AppTeste {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.0
    }
}

impl Drop for AppTeste {
    fn drop(&mut self) {
        if let Some(pasta) = self.0.caminho.parent() {
            let _ = std::fs::remove_dir_all(pasta);
        }
    }
}

fn app(nome: &str) -> AppTeste {
    let pasta = std::env::temp_dir().join(format!("nvt-app-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    AppTeste(App::com_caminho(pasta.join("nv-tuner.json")).unwrap())
}

fn hags(s: &SistemaFalso) -> Option<u32> {
    s.ler_dword(Raiz::Hklm, CHAVE_HAGS, VALOR_HAGS).unwrap()
}

fn gravados(n: usize) -> Result<Resultado, Recusa> {
    Ok(Resultado {
        confirmadas: n,
        falhas: Vec::new(),
    })
}

/// Carregar e gravar o estado são do que `aplicar_na_vez` roda: com a janela
/// aberta, ele não é nem chamado.
#[test]
fn com_a_janela_aberta_o_aplicar_nao_carrega_nem_grava_o_estado() {
    let nome = |qual| format!(r"Global\FrameTune.Teste.{}.app.{qual}", std::process::id());
    let (janela, aplicar) = (nome("janela"), nome("aplicar"));
    let nomes = Nomes {
        janela: &janela,
        aplicar: &aplicar,
    };
    let _aberta = exclusao::publicar(nomes.janela).unwrap();
    let r = aplicar_na_vez(&nomes, || panic!("leu o estado com a janela aberta"));
    assert_eq!(r, (0, "adiado: janela do FrameTune aberta".to_owned()));
}

#[test]
fn sem_nvidia_aplica_so_o_windows() {
    let mut app = app("sem-nvidia");
    let m = MaquinaFalsa::sem_nvidia();
    let mut s = SistemaFalso::default();

    let p = app.painel_em(&m, &s);
    assert!(p.sem_nvidia);
    assert_eq!((p.erro_driver, p.gpu), (None, None));
    // Registro vazio: o HAGS e as otimizações em janela.
    assert_eq!((p.pendentes, p.sistema.len(), p.ajustes_globais), (2, 2, 0));
    assert!(p.tela.is_empty());
    // O jogo aparece, sem ajuste de driver e sem dica de recurso da NVIDIA.
    assert_eq!(p.jogos.len(), 1);
    assert_eq!((p.jogos[0].ajustes, p.jogos[0].pendentes), (0, 0));
    assert!(p.jogos[0].orientacoes.is_empty());

    assert_eq!(app.aplicar_em(&m, &mut s), gravados(2));
    assert_eq!(hags(&s), Some(2));
    assert!(app.estado.originais.is_empty());
    assert!(app.estado.perfis_criados.is_empty());
    assert_eq!(app.estado.tela, None);
    assert_eq!(app.painel_em(&m, &s).pendentes, 0);
}

#[test]
fn sem_nvidia_a_tarefa_do_logon_tambem_aplica() {
    let mut app = app("logon");
    let mut s = SistemaFalso::como_system();
    // Só o HKLM: as otimizações em janela são do HKCU.
    assert_eq!(
        app.aplicar_em(&MaquinaFalsa::sem_nvidia(), &mut s),
        gravados(1)
    );
    assert_eq!(hags(&s), Some(2));
}

#[test]
fn sem_nvidia_corrige_o_valor_ruim_e_desfazer_o_recria() {
    let mut app = app("ruim");
    let m = MaquinaFalsa::sem_nvidia();
    let mut s = SistemaFalso::default();
    let chave = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Scheduler";
    let ler = |s: &SistemaFalso| s.ler_dword(Raiz::Hklm, chave, "EnablePreemption").unwrap();
    s.gravar_dword(Raiz::Hklm, chave, "EnablePreemption", 0)
        .unwrap();

    let p = app.painel_em(&m, &s);
    assert!(
        p.sistema
            .iter()
            .any(|d| d.ends_with("EnablePreemption: apagar (volta ao padrão do Windows)")),
        "{:?}",
        p.sistema
    );
    assert_eq!(app.aplicar_em(&m, &mut s), gravados(3));
    assert_eq!(ler(&s), None);
    assert_eq!(app.desfazer_em(&m, &mut s), gravados(3));
    assert_eq!(ler(&s), Some(0));
}

/// Placa removida: a NVAPI do driver antigo ainda abre, sem GPU nenhuma.
#[test]
fn sem_nvidia_com_resto_de_driver_nao_toca_nele() {
    let mut app = app("resto");
    let resto = DriverFalso::novo(62140, Vec::new());
    let m = MaquinaFalsa::maquina(Ok(false), Some(resto));
    let mut s = SistemaFalso::default();
    assert!(app.painel_em(&m, &s).sem_nvidia);
    assert_eq!(app.aplicar_em(&m, &mut s), gravados(2));
    app.desfazer_em(&m, &mut s).unwrap();
    assert_eq!(m.driver_falso().gravacoes(), 0);
    assert_eq!(m.hz.get(), 60);
}

#[test]
fn com_nvidia_e_driver_ok_aplica_tudo() {
    let mut app = app("com-nvidia");
    let mut m = MaquinaFalsa::com_nvidia();
    // Só a leitura do driver vale, e a placa nem é procurada.
    m.placa = Err("não é lida".into());
    m.hags_sem_nvidia = EstadoHags::Desconhecido;
    let mut s = SistemaFalso::default();
    let p = app.painel_em(&m, &s);
    assert!(!p.sem_nvidia);
    assert_eq!(p.gpu.as_deref(), Some("turing · driver 621.40"));

    let r = app.aplicar_em(&m, &mut s).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert!(m.driver_falso().gravacoes() > 0);
    assert_eq!(m.hz.get(), 144);
    assert_eq!(hags(&s), Some(2));
}

/// Um valor gravado no perfil de um jogo aparece como pendente, é removido e o
/// Desfazer o devolve.
#[test]
fn correcao_do_driver_conta_como_pendente_e_o_desfazer_devolve() {
    let mut app = app("correcao");
    let m = MaquinaFalsa::com_nvidia();
    let d = m.driver_falso();
    d.adicionar_perfil_predefinido("Counter-Strike 2", &["cs2.exe"], &[]);
    let perfil = ProfileRef::Named("Counter-Strike 2".into());
    let silk = app.regras.catalogo.get("silk_suavizacao").unwrap().id;
    let mut s = SistemaFalso::default();
    let antes = app.painel_em(&m, &s);
    d.mudar_pelo_usuario(&perfil, silk, 3);

    let p = app.painel_em(&m, &s);
    assert_eq!(p.pendentes, antes.pendentes + 1);
    assert_eq!((p.jogos[0].ajustes, p.jogos[0].pendentes), (0, 1));

    let r = app.aplicar_em(&m, &mut s).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert!(!d.proprias(&perfil).contains_key(&silk));
    assert_eq!(app.painel_em(&m, &s).pendentes, 0);

    app.desfazer_em(&m, &mut s).unwrap();
    assert_eq!(d.proprias(&perfil).get(&silk), Some(&3));
}

#[test]
fn com_nvidia_e_driver_falhando_recusa() {
    // Sem saber se há placa, vale o mesmo que com ela.
    for (nome, placa) in [
        ("falha", Ok(true)),
        ("sem-saber", Err("SetupAPI".to_owned())),
    ] {
        let mut app = app(nome);
        let m = MaquinaFalsa::maquina(placa, None);
        let mut s = SistemaFalso::default();
        let p = app.painel_em(&m, &s);
        assert!(!p.sem_nvidia);
        assert_eq!(
            p.erro_driver.as_deref(),
            Some("driver NVIDIA: NVAPI falhou")
        );
        let recusa = Err(Recusa::Driver("NVAPI falhou".into()));
        assert_eq!(app.aplicar_em(&m, &mut s), recusa);
        assert_eq!(app.desfazer_em(&m, &mut s), recusa);
        assert!(app.estado.ligado);
        assert_eq!(s.gravacoes, 0);
        assert!(!app.caminho.exists());
    }
}

#[test]
fn desfazer_sem_nvidia_volta_o_windows_e_guarda_o_driver() {
    let mut app = app("desfazer");
    let com = MaquinaFalsa::com_nvidia();
    let mut s = SistemaFalso::default();
    app.aplicar_em(&com, &mut s).unwrap();
    let antes = app.estado.clone();
    assert!(!antes.originais.is_empty() && antes.tela.is_some());
    let gravacoes = com.driver_falso().gravacoes();

    let r = app.desfazer_em(&MaquinaFalsa::sem_nvidia(), &mut s);
    assert_eq!(r, gravados(2));
    assert_eq!(hags(&s), None);
    let esperado = Estado {
        ligado: false,
        sistema: Vec::new(),
        ..antes
    };
    assert_eq!(app.estado, esperado);
    assert_eq!(Estado::carregar(&app.caminho), (esperado, None));

    // A placa volta: os originais guardados ainda servem.
    app.estado.ligado = true;
    app.aplicar_em(&com, &mut s).unwrap();
    assert_eq!(com.driver_falso().gravacoes(), gravacoes);
    app.desfazer_em(&com, &mut s).unwrap();
    assert!(app.estado.originais.is_empty() && app.estado.tela.is_none());
    assert_eq!(com.hz.get(), 60);
    assert!(com.driver_falso().proprias(&ProfileRef::Base).is_empty());
}

#[test]
fn desfazer_sem_nvidia_desliga_mesmo_sem_nada_no_windows() {
    let mut app = app("so-desliga");
    let mut s = SistemaFalso::default();
    let r = app.desfazer_em(&MaquinaFalsa::sem_nvidia(), &mut s);
    assert_eq!(r, Ok(Resultado::default()));
    assert!(!Estado::carregar(&app.caminho).0.ligado);
}

/// Energia e boot, num X3D de dois CCDs sem placa NVIDIA: a tarefa do logon
/// aplica e o Desfazer volta.
#[test]
fn a_tarefa_do_logon_aplica_energia_e_boot() {
    let mut app = app("ambiente");
    let mut m = MaquinaFalsa::sem_nvidia();
    m.processador = Some(Processador {
        nome: "AMD Ryzen 9 9950X3D 16-Core Processor".into(),
        nucleos: 16,
    });
    m.energia.borrow_mut().ativo = ALTO_DESEMPENHO;
    m.energia
        .borrow_mut()
        .definir(EQUILIBRADO, Indice::CpuOciosoDesligado, Fonte::Tomada, 1);
    m.boot
        .borrow_mut()
        .elementos
        .insert("useplatformclock", true);
    let mut s = SistemaFalso::como_system();

    let p = app.painel_em(&m, &s);
    assert!(
        p.sistema.iter().any(|d| d.contains("Equilibrado")),
        "{:?}",
        p.sistema
    );
    // HAGS, o índice, o plano e o BCD.
    assert_eq!(p.pendentes, 4);
    assert_eq!(app.aplicar_em(&m, &mut s), gravados(4));
    assert_eq!(m.energia.borrow().ativo, EQUILIBRADO);
    assert!(m.boot.borrow().elementos.is_empty());
    assert_eq!(app.painel_em(&m, &s).pendentes, 0);

    assert_eq!(app.desfazer_em(&m, &mut s), gravados(4));
    assert_eq!(m.energia.borrow().ativo, ALTO_DESEMPENHO);
    assert!(m.boot.borrow().elementos["useplatformclock"]);
    assert!(app.estado.ambiente.is_empty());
}

#[test]
fn hags_sem_nvidia_vem_da_leitura_que_nao_passa_pelo_driver() {
    for (nome, lido) in [
        ("ligado", EstadoHags::Ligado),
        ("sem-suporte", EstadoHags::SemSuporte),
        ("desconhecido", EstadoHags::Desconhecido),
    ] {
        let mut app = app(nome);
        // O resto de driver diria "desligado"; não é ele que vale.
        let resto = DriverFalso::novo(62140, Vec::new());
        resto.definir_hags(EstadoHags::Desligado);
        let mut m = MaquinaFalsa::maquina(Ok(false), Some(resto));
        m.hags_sem_nvidia = lido;
        let mut s = SistemaFalso::default();
        // Só as otimizações em janela; o HAGS fica sem o valor.
        assert_eq!(app.aplicar_em(&m, &mut s), gravados(1));
        assert_eq!(hags(&s), None, "{lido:?}");
    }
}

/// Desktop com dois módulos DDR4-3200 rodando em 2133 (XMP desligado).
fn sem_xmp() -> Option<Smbios> {
    let modulo = exemplos::modulo(0x54, 0x1A, 0x09, 2133, 2133, "CMK16GX4M2B3200C16");
    smbios::interpretar(&exemplos::tabela(&[
        exemplos::chassi(0x03),
        modulo.clone(),
        modulo,
    ]))
}

/// A linha da BIOS aparece com e sem NVIDIA, ligado ou não e até com o driver
/// falhando, e não é ajuste pendente.
#[test]
fn xmp_desligado_e_so_informado() {
    for (nome, mut m) in [
        ("xmp-com", MaquinaFalsa::com_nvidia()),
        ("xmp-sem", MaquinaFalsa::sem_nvidia()),
        ("xmp-driver", MaquinaFalsa::maquina(Ok(true), None)),
    ] {
        let mut app = app(nome);
        let mut s = SistemaFalso::default();
        let antes = app.painel_em(&m, &s);
        assert_eq!(antes.xmp, None);
        m.smbios = sem_xmp();
        let p = app.painel_em(&m, &s);
        let x = p.xmp.expect("XMP desligado");
        assert_eq!((x.atual, x.vendida), (2133, 3200), "{nome}");
        assert_eq!(
            (p.pendentes, p.sistema.len()),
            (antes.pendentes, antes.sistema.len()),
            "{nome}"
        );
        if app.aplicar_em(&m, &mut s).is_ok() {
            app.desfazer_em(&m, &mut s).unwrap();
            let p = app.painel_em(&m, &s);
            assert!(!p.ligado && p.xmp.is_some(), "{nome}");
        }
    }
}

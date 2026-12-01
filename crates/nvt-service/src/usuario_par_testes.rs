//! Par real: o `Agente` do `nvt-agente` conversa com o `Coordenador` do serviço
//! (P07). Só pastas temporárias, amostras sintéticas e processos falsos.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use nvt_agente::config_jogo::{AmbienteJogo, GravadorJogo, GravadorReal};
use nvt_agente::{
    Agente, Controle, EscritaUsuario, Estado, LeituraUsuario, Persistencia, Transporte, ValorLido,
};
use nvt_detect::{FonteProcessos, ListaIndisponivel, Processo};
use nvt_engine::Portao;
use nvt_ipc::FatoTela;
use nvt_jogocfg::pastas::PastasFixas;
use nvt_jogocfg::steam::SteamPathFixo;
use nvt_jogocfg::{Hash, Resultado};

use super::*;
use crate::teste_util::{DirTemp, Memoria, cliente, juncao};

const CAPTURA: &str = "windows-captura-historica-off";
const R6: &str = "jogo-limite-no-jogo-r6";
const SOURCE2: &str = "jogo-limite-launch-source2";
const DVR: SettingUsuario = SettingUsuario::GameDvrCapturaHistorica;

const R6_INI: &str = "[DISPLAY]\r\nFPSLimit=60\r\nVSync=0\r\n";
const LOGIN: &str = r#""users"
{
	"76561197960265729"
	{
		"MostRecent"		"1"
	}
}
"#;
const LOCALCONFIG: &str = r#""UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"730"
					{
						"LaunchOptions"		"-novid"
					}
					"570"
					{
						"LaunchOptions"		""
					}
				}
			}
		}
	}
}
"#;

type Valores = Rc<RefCell<BTreeMap<SettingUsuario, ValorLido>>>;

fn dword(v: u32) -> ValorLido {
    ValorLido {
        valor: ValorUsuario::Dword(v),
        registro_dx_presente: false,
        outros_tokens_dx: false,
    }
}

#[derive(Clone)]
struct Windows {
    valores: Valores,
    gravacoes: Rc<Cell<usize>>,
    /// A escrita falha sem mudar nada.
    falhar: Rc<Cell<bool>>,
    /// Depois de escrito, o destino deixa de ser legível.
    sumir: Rc<Cell<bool>>,
}

impl LeituraUsuario for Windows {
    fn ler(&self, destino: &SettingUsuario) -> io::Result<ValorLido> {
        self.valores
            .borrow()
            .get(destino)
            .cloned()
            .ok_or_else(|| io::Error::other("indisponível"))
    }

    fn tela(&self) -> Fato<FatoTela> {
        Fato::Desconhecido
    }
}

impl EscritaUsuario for Windows {
    fn escrever(
        &mut self,
        destino: &SettingUsuario,
        _: &ValorLido,
        pedido: &ValorLido,
        _: bool,
        autorizar: &mut dyn FnMut() -> io::Result<()>,
    ) -> io::Result<()> {
        autorizar()?;
        if self.falhar.get() {
            return Err(io::Error::other("escrita recusada pelo Windows"));
        }
        self.valores
            .borrow_mut()
            .insert(destino.clone(), pedido.clone());
        self.gravacoes.set(self.gravacoes.get() + 1);
        if self.sumir.get() {
            self.valores.borrow_mut().remove(destino);
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Procs(Arc<Mutex<Vec<String>>>);

impl FonteProcessos for Procs {
    fn processos(&self) -> Vec<Processo> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|n| Processo::new(n.clone(), 10, 1))
            .collect()
    }

    fn ler(&self) -> Result<Vec<Processo>, ListaIndisponivel> {
        Ok(self.processos())
    }
}

/// Escrita de terceiro, uma vez, em volta da próxima gravação do agente.
type Terceiro = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

#[derive(Clone)]
struct Gravador {
    gravacoes: Rc<Cell<usize>>,
    queda: Rc<Cell<bool>>,
    antes: Terceiro,
    depois: Terceiro,
}

impl GravadorJogo for Gravador {
    fn gravar(&self, raiz: &Path, caminho: &Path, novo: &[u8], hash: &Hash) -> Resultado<Hash> {
        let terceiro = self.antes.take();
        if let Some(f) = terceiro {
            f();
        }
        let h = GravadorReal.gravar(raiz, caminho, novo, hash)?;
        let terceiro = self.depois.take();
        if let Some(f) = terceiro {
            f();
        }
        self.gravacoes.set(self.gravacoes.get() + 1);
        assert!(!self.queda.get(), "queda depois de gravar o arquivo");
        Ok(h)
    }
}

#[derive(Clone, Default)]
struct EstadoAgenteMem(Rc<RefCell<Vec<u8>>>);

impl Persistencia for EstadoAgenteMem {
    fn carregar(&self) -> io::Result<Estado> {
        let d = self.0.borrow();
        if d.is_empty() {
            return Ok(Estado::default());
        }
        Ok(serde_json::from_slice(&d)?)
    }

    fn salvar(&self, estado: &Estado) -> io::Result<()> {
        *self.0.borrow_mut() = serde_json::to_vec(estado)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Falha {
    Nenhuma,
    /// O enésimo relato (a partir de 1) não chega ao serviço.
    Antes(usize),
    /// O enésimo relato é processado, mas a resposta se perde.
    Depois(usize),
}

/// Transporte que passa pelo JSON real do protocolo e chama o coordenador real.
#[derive(Clone)]
struct Fio {
    servico: Rc<RefCell<Coordenador>>,
    agora: Rc<Cell<Instant>>,
    falha: Rc<Cell<Falha>>,
    sessao: Rc<Cell<u32>>,
    trocas: Rc<RefCell<Vec<(Requisicao, Resposta)>>>,
}

impl Transporte for Fio {
    fn trocar(&mut self, req: &Requisicao) -> io::Result<Resposta> {
        let req: Requisicao = serde_json::from_slice(&serde_json::to_vec(req)?)?;
        let mut perder_resposta = false;
        if matches!(req, Requisicao::AgenteRelatar { .. }) {
            match self.falha.get() {
                Falha::Nenhuma => {}
                Falha::Antes(1) => {
                    self.falha.set(Falha::Nenhuma);
                    return Err(io::Error::other("relato não entregue"));
                }
                Falha::Depois(1) => {
                    self.falha.set(Falha::Nenhuma);
                    perder_resposta = true;
                }
                Falha::Antes(n) => self.falha.set(Falha::Antes(n - 1)),
                Falha::Depois(n) => self.falha.set(Falha::Depois(n - 1)),
            }
        }
        let resposta = self
            .servico
            .borrow_mut()
            .tratar(&cliente("A", self.sessao.get()), &req, self.agora.get(), 12)
            .expect("pedido do agente");
        self.trocas
            .borrow_mut()
            .push((req.clone(), resposta.clone()));
        if perder_resposta {
            return Err(io::Error::other("resposta perdida"));
        }
        Ok(serde_json::from_slice(&serde_json::to_vec(&resposta)?)?)
    }
}

struct Par {
    dir: DirTemp,
    usuarios: Memoria,
    estado: EstadoAgenteMem,
    windows: Windows,
    procs: Procs,
    gravador: Gravador,
    fio: Fio,
    agente: Agente<Windows, Fio>,
    geracao: u64,
}

fn abrir(memoria: &Memoria, geracao: u64) -> Coordenador {
    let mut c = Coordenador::abrir(
        memoria.clone(),
        &ConjuntoRegras::embutido().unwrap(),
        Some(22631),
        geracao,
    )
    .unwrap();
    c.definir_preferencias(&Preferences {
        limite_fps: Some(141),
        ..Default::default()
    });
    c.atualizar_restauracao(geracao, geracao > 0);
    c
}

fn escrever(p: &Path, texto: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, texto).unwrap();
}

fn montar(
    dir: &DirTemp,
    windows: &Windows,
    procs: &Procs,
    gravador: &Gravador,
    fio: &Fio,
) -> Agente<Windows, Fio> {
    let mut a = Agente::novo(
        windows.clone(),
        fio.clone(),
        Portao::new(procs.clone()),
        fio.sessao.get(),
    )
    .unwrap();
    let mut ambiente = AmbienteJogo::do_usuario();
    ambiente.pastas = Box::new(PastasFixas {
        documentos: dir.0.join("Documentos"),
        local_app_data: dir.0.join("Local"),
    });
    ambiente.steam = Box::new(SteamPathFixo(Some(dir.0.join("Steam"))));
    ambiente.gravador = Box::new(gravador.clone());
    a.definir_ambiente_jogo(ambiente);
    a
}

impl Par {
    /// Aceita as regras, aplica tudo pelo par real e confere que aplicou.
    fn com(regras: &[&str]) -> Self {
        let dir = DirTemp::criado("par");
        let usuarios = Memoria::default();
        let windows = Windows {
            valores: Rc::new(RefCell::new([(DVR, dword(1))].into())),
            gravacoes: Rc::default(),
            falhar: Rc::default(),
            sumir: Rc::default(),
        };
        let procs = Procs::default();
        let gravador = Gravador {
            gravacoes: Rc::default(),
            queda: Rc::default(),
            antes: Rc::default(),
            depois: Rc::default(),
        };
        let fio = Fio {
            servico: Rc::new(RefCell::new(abrir(&usuarios, 0))),
            agora: Rc::new(Cell::new(Instant::now())),
            falha: Rc::new(Cell::new(Falha::Nenhuma)),
            sessao: Rc::new(Cell::new(1)),
            trocas: Rc::default(),
        };
        let agente = montar(&dir, &windows, &procs, &gravador, &fio);
        let mut p = Self {
            dir,
            usuarios,
            estado: EstadoAgenteMem::default(),
            windows,
            procs,
            gravador,
            fio,
            agente,
            geracao: 0,
        };
        escrever(&p.r6(), R6_INI);
        escrever(&p.dir.0.join(r"Steam\config\loginusers.vdf"), LOGIN);
        escrever(&p.localconfig(), LOCALCONFIG);
        for regra in regras {
            p.aceitar(regra);
        }
        p.passos(4);
        p.conferir_aplicado(regras);
        p.sem_recusa();
        p.fio.trocas.borrow_mut().clear();
        p
    }

    fn aceitar(&self, regra: &str) {
        self.definir_aceite(regra, true);
    }

    fn definir_aceite(&self, regra: &str, aceito: bool) {
        let req = Requisicao::DefinirAceiteExperimental {
            regra: regra.into(),
            aceito,
        };
        let r =
            self.fio
                .servico
                .borrow_mut()
                .tratar(&cliente("A", 1), &req, self.fio.agora.get(), 12);
        assert_eq!(r, Some(Resposta::Ok));
    }

    fn r6(&self) -> PathBuf {
        self.dir
            .0
            .join(r"Documentos\My Games\Rainbow Six - Siege")
            .join("0f0e0d0c-aaaa-bbbb-cccc-000000000001")
            .join("GameSettings.ini")
    }

    fn localconfig(&self) -> PathBuf {
        self.dir.0.join(r"Steam\userdata\1\config\localconfig.vdf")
    }

    fn dvr(&self) -> ValorUsuario {
        self.windows.valores.borrow()[&DVR].valor.clone()
    }

    fn r6_texto(&self) -> String {
        std::fs::read_to_string(self.r6()).unwrap()
    }

    fn steam_texto(&self) -> String {
        std::fs::read_to_string(self.localconfig()).unwrap()
    }

    fn conferir_aplicado(&self, regras: &[&str]) {
        assert_eq!(
            self.dvr() == ValorUsuario::Dword(0),
            regras.contains(&CAPTURA)
        );
        assert_eq!(
            self.r6_texto().contains("FPSLimit=141"),
            regras.contains(&R6)
        );
        assert_eq!(
            self.steam_texto().matches("+fps_max 141").count(),
            if regras.contains(&SOURCE2) { 2 } else { 0 }
        );
    }

    fn passo(&mut self) -> io::Result<Controle> {
        self.passo_em(Duration::from_secs(61))
    }

    fn passo_em(&mut self, d: Duration) -> io::Result<Controle> {
        let agora = self.fio.agora.get() + d;
        self.fio.agora.set(agora);
        self.agente.passo(&self.estado, agora, false)
    }

    /// Como o laço do agente: um erro do ciclo só adia a próxima tentativa.
    fn passos(&mut self, n: usize) {
        for _ in 0..n {
            let _ = self.passo();
        }
    }

    /// “Desfazer tudo”: nova geração, autonomia pausada.
    fn desfazer(&mut self) {
        self.geracao += 1;
        self.fio
            .servico
            .borrow_mut()
            .atualizar_restauracao(self.geracao, true);
    }

    fn reiniciar_servico(&mut self) {
        *self.fio.servico.borrow_mut() = abrir(&self.usuarios, self.geracao);
    }

    fn reiniciar_agente(&mut self) {
        self.agente = montar(
            &self.dir,
            &self.windows,
            &self.procs,
            &self.gravador,
            &self.fio,
        );
    }

    fn abrir_processos(&self, nomes: &[&str]) {
        *self.procs.0.lock().unwrap() = nomes.iter().map(|n| (*n).to_owned()).collect();
    }

    fn pendente(&self) -> bool {
        let servico = self.fio.servico.borrow();
        let restaurada = servico
            .sessoes
            .get(&cliente("A", self.fio.sessao.get()))
            .map_or(0, |s| s.restaurada);
        servico.geracao() > restaurada
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.estado.0.borrow()).unwrap()
    }

    fn editar(&self, f: impl FnOnce(&mut serde_json::Value)) {
        let mut v = self.json();
        f(&mut v);
        *self.estado.0.borrow_mut() = serde_json::to_vec(&v).unwrap();
    }

    fn historico(&self) -> Vec<EntradaHistorico> {
        let mut r = Resposta::Historico { entradas: vec![] };
        self.fio
            .servico
            .borrow()
            .projetar(&cliente("A", 1), &mut r, 500, self.fio.agora.get());
        let Resposta::Historico { entradas } = r else {
            unreachable!()
        };
        entradas
    }

    /// Entradas de restauração gravada e confirmada de uma setting.
    fn restauradas(&self, setting: &str) -> usize {
        self.historico()
            .iter()
            .filter(|e| {
                e.acao == AcaoHistorico::Restauracao
                    && e.setting.as_deref() == Some(setting)
                    && e.descricao.contains("confirmad")
            })
            .count()
    }

    fn relatos(&self) -> usize {
        self.fio
            .trocas
            .borrow()
            .iter()
            .filter(|(r, _)| matches!(r, Requisicao::AgenteRelatar { .. }))
            .count()
    }

    fn sem_recusa(&self) {
        for (req, r) in self.fio.trocas.borrow().iter() {
            assert!(
                !matches!(r, Resposta::Erro { .. }),
                "recusado: {req:?} -> {r:?}"
            );
        }
    }

    /// Cada relato leva só a família da sua tarefa.
    fn sem_relato_misto(&self) {
        let trocas = self.fio.trocas.borrow();
        let tarefas_jogo: BTreeSet<u64> = trocas
            .iter()
            .filter_map(|(_, r)| match r {
                Resposta::PlanoAgente(p) => p.tarefa_jogo.as_ref().map(|t| t.tarefa.id_tarefa),
                _ => None,
            })
            .collect();
        for (req, _) in trocas.iter() {
            if let Requisicao::AgenteRelatar {
                id_tarefa,
                resultados,
                resultados_jogo,
                ..
            } = req
            {
                if tarefas_jogo.contains(id_tarefa) {
                    assert!(resultados.is_empty(), "{req:?}");
                } else {
                    assert!(resultados_jogo.is_empty(), "{req:?}");
                }
            }
        }
    }

    fn conferir_original(&self) {
        assert_eq!(self.dvr(), ValorUsuario::Dword(1));
        assert_eq!(self.r6_texto(), R6_INI);
        assert_eq!(self.steam_texto(), LOCALCONFIG);
    }

    fn concluida(&self) {
        self.conferir_original();
        assert!(!self.pendente(), "geração não concluída");
        assert_eq!(self.json()["sessoes"]["1"]["geracao"], self.geracao);
    }

    /// Depois de concluída, nenhuma tarefa, relato ou gravação a mais.
    fn estavel(&mut self) {
        let foto = |p: &Self| {
            (
                p.windows.gravacoes.get(),
                p.gravador.gravacoes.get(),
                p.relatos(),
                p.historico().len(),
            )
        };
        let antes = foto(self);
        self.passos(5);
        assert_eq!(foto(self), antes);
    }
}

#[test]
fn desfazer_com_windows_jogo_ou_ambos_conclui() {
    for regras in [
        &[CAPTURA, R6][..],
        &[CAPTURA],
        &[R6],
        &[SOURCE2],
        &[CAPTURA, R6, SOURCE2],
    ] {
        let mut p = Par::com(regras);
        p.desfazer();
        p.passos(3);
        p.sem_recusa();
        p.sem_relato_misto();
        p.concluida();
        for (setting, regra) in [
            ("gamedvr_captura_historica", CAPTURA),
            ("r6_fps_limit", R6),
            ("cs2_fps_max", SOURCE2),
            ("dota2_fps_max", SOURCE2),
        ] {
            assert_eq!(
                p.restauradas(setting),
                usize::from(regras.contains(&regra)),
                "{setting} com {regras:?}"
            );
        }
        p.estavel();
    }
}

#[test]
fn geracoes_seguidas_concluem() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.desfazer();
    p.desfazer();
    p.passos(3);
    p.concluida();
    p.desfazer();
    p.passos(3);
    p.sem_recusa();
    p.concluida();
}

#[test]
fn steam_aberta_adia_so_o_jogo_e_conclui_depois() {
    let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
    p.abrir_processos(&["steam.exe"]);
    p.desfazer();
    p.passos(3);
    assert_eq!(p.dvr(), ValorUsuario::Dword(1), "Windows não espera");
    assert_eq!(p.r6_texto(), R6_INI, "R6 não exige a Steam fechada");
    assert_ne!(p.steam_texto(), LOCALCONFIG);
    assert!(p.pendente());
    assert_eq!(p.json()["sessoes"]["1"]["geracao"], 0);
    let ui = p
        .fio
        .servico
        .borrow()
        .config_jogo_ui(&cliente("A", 1), p.fio.agora.get());
    assert!(
        ui["cs2"]
            .orientacoes
            .contains(&OrientacaoConfigJogo::FecharSteam)
    );
    // A espera não vira laço de relatos nem de histórico.
    let antes = (p.relatos(), p.historico().len());
    p.passos(10);
    assert_eq!((p.relatos(), p.historico().len()), antes);
    assert!(p.pendente());

    p.abrir_processos(&[]);
    p.passos(3);
    p.sem_recusa();
    p.sem_relato_misto();
    p.concluida();
    assert_eq!(p.restauradas("gamedvr_captura_historica"), 1);
    assert_eq!(p.restauradas("r6_fps_limit"), 1);
    assert_eq!(p.restauradas("cs2_fps_max"), 1);
    p.estavel();
}

#[test]
fn jogo_aberto_espera_e_conclui_depois_de_fechar() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.abrir_processos(&["RainbowSix.exe"]);
    p.desfazer();
    p.passos(4);
    p.sem_recusa();
    p.sem_relato_misto();
    assert!(p.pendente());
    assert!(p.r6_texto().contains("FPSLimit=141"));
    p.abrir_processos(&[]);
    p.passos(3);
    p.sem_recusa();
    p.concluida();
}

#[test]
fn jogo_pendente_conclui_em_segundos_sem_esperar_o_minuto() {
    let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
    p.abrir_processos(&["steam.exe"]);
    p.desfazer();
    p.passos(2);
    p.abrir_processos(&[]);
    for _ in 0..4 {
        p.passo_em(Duration::from_secs(5)).unwrap();
    }
    p.concluida();
}

#[test]
fn falha_de_transporte_em_cada_relato_nao_perde_nem_duplica() {
    for falha in [
        Falha::Antes(1),
        Falha::Depois(1),
        Falha::Antes(2),
        Falha::Depois(2),
    ] {
        for (servico, agente) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut p = Par::com(&[CAPTURA, R6]);
            let (w, j) = (p.windows.gravacoes.get(), p.gravador.gravacoes.get());
            p.desfazer();
            p.fio.falha.set(falha);
            p.passos(1);
            assert_eq!(p.fio.falha.get(), Falha::Nenhuma, "falha exercida");
            if servico {
                p.reiniciar_servico();
            }
            if agente {
                p.reiniciar_agente();
            }
            p.passos(5);
            p.concluida();
            assert_eq!(p.windows.gravacoes.get(), w + 1);
            assert_eq!(p.gravador.gravacoes.get(), j + 1);
            for setting in ["gamedvr_captura_historica", "r6_fps_limit"] {
                let n = p.restauradas(setting);
                // O relato que nunca chegou ao serviço reiniciado só pode faltar.
                assert!(
                    n == 1 || (n == 0 && servico && matches!(falha, Falha::Antes(_))),
                    "{setting}: {n} com {falha:?}, {servico}, {agente}"
                );
            }
            p.estavel();
        }
    }
}

#[test]
fn reinicios_com_a_steam_aberta_nao_prendem() {
    let mut p = Par::com(&[CAPTURA, SOURCE2]);
    p.abrir_processos(&["steam.exe"]);
    p.desfazer();
    for _ in 0..3 {
        p.passos(2);
        p.reiniciar_servico();
        p.passos(2);
        p.reiniciar_agente();
        assert_ne!(p.steam_texto(), LOCALCONFIG);
        assert!(p.pendente());
    }
    p.abrir_processos(&[]);
    p.passos(4);
    p.sem_recusa();
    p.concluida();
    assert_eq!(p.restauradas("gamedvr_captura_historica"), 1);
}

#[test]
fn queda_do_agente_depois_de_gravar_o_arquivo() {
    let mut p = Par::com(&[CAPTURA, R6]);
    let j = p.gravador.gravacoes.get();
    p.desfazer();
    p.gravador.queda.set(true);
    assert!(catch_unwind(AssertUnwindSafe(|| p.passo())).is_err());
    p.gravador.queda.set(false);
    p.reiniciar_agente();
    p.passos(4);
    p.sem_recusa();
    p.concluida();
    assert_eq!(p.gravador.gravacoes.get(), j + 1, "sem dupla gravação");
}

/// Trabalho que a versão anterior deixou: jogo no relato da tarefa do Windows.
fn prender(p: &mut Par, jogo_voltou: bool) {
    p.desfazer();
    p.fio.falha.set(Falha::Antes(1));
    let _ = p.passo();
    let fato = p.fio.servico.borrow().sessoes[&cliente("A", 1)].fatos_jogo[0].clone();
    let r = ResultadoJogo {
        destino: DestinoJogoIpc {
            alvo: fato.alvo.clone(),
            setting: "r6_fps_limit".into(),
            instancia: fato.instancia.clone(),
        },
        status: if jogo_voltou {
            StatusMudanca::Aplicada
        } else {
            StatusMudanca::Pendente
        },
        motivo: None,
        antes: Some(ValorJogoIpc::Inteiro(141)),
        depois: Some(ValorJogoIpc::Inteiro(60)),
        hash_antes: fato.hash.clone(),
        hash_depois: fato.hash.clone(),
        chaves_alteradas: vec![],
    };
    if jogo_voltou {
        escrever(&p.r6(), R6_INI);
    }
    p.editar(|v| {
        let t = &mut v["sessoes"]["1"]["trabalho"];
        assert_eq!(t["pronto"], true);
        assert_eq!(t["confirmado"], false);
        t["resultados_jogo"] = serde_json::json!([r]);
        t["geracao_concluida"] = if jogo_voltou { 1.into() } else { ().into() };
        if jogo_voltou {
            let a = &mut v["jogo"]["arquivos"][0];
            a["chaves"] = serde_json::json!([]);
            a["hash_depois"] = ().into();
            a["geracao"] = 1.into();
        }
    });
    p.reiniciar_agente();
}

#[test]
fn estado_preso_pela_versao_anterior_se_recupera() {
    for jogo_voltou in [false, true] {
        for reiniciar_servico in [false, true] {
            let mut p = Par::com(&[CAPTURA, R6]);
            prender(&mut p, jogo_voltou);
            let original = p.json()["jogo"]["arquivos"][0]["hash_original"].clone();
            if reiniciar_servico {
                p.reiniciar_servico();
            }
            if !jogo_voltou {
                // Com o jogo aberto, recuperar não declara nada restaurado.
                p.abrir_processos(&["RainbowSix.exe"]);
                p.passos(4);
                assert!(p.pendente());
                assert_eq!(p.json()["sessoes"]["1"]["geracao"], 0);
                assert!(p.r6_texto().contains("FPSLimit=141"));
                p.abrir_processos(&[]);
            }
            p.passos(4);
            p.concluida();
            assert_eq!(p.json()["jogo"]["arquivos"][0]["hash_original"], original);
            assert!(p.dir.0.join(r"Local\nv-tuner\backups\r6-siege").is_dir());
            p.estavel();
        }
    }
}

#[test]
fn relato_recusado_em_uso_normal_nao_prende_o_agente() {
    let mut p = Par::com(&[R6]);
    p.aceitar(CAPTURA);
    p.fio.falha.set(Falha::Antes(1));
    assert!(p.passo().is_err());
    // Mesma tarefa, conteúdo que o serviço nunca aceita.
    p.editar(|v| v["sessoes"]["1"]["trabalho"]["resultados"] = serde_json::json!([]));
    p.reiniciar_agente();
    p.passos(4);
    assert_eq!(p.dvr(), ValorUsuario::Dword(0));
    assert_eq!(
        p.json()["destinos"].as_array().unwrap().len(),
        1,
        "o snapshot fica"
    );
    p.desfazer();
    p.passos(3);
    p.concluida();
}

#[test]
fn falha_de_gravacao_do_servico_mantem_o_relato_para_repetir() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.desfazer();
    p.usuarios.falhar.set(true);
    p.passos(3);
    assert!(p.pendente());
    p.usuarios.falhar.set(false);
    p.passos(4);
    p.concluida();
    assert_eq!(p.restauradas("gamedvr_captura_historica"), 1);
    assert_eq!(p.restauradas("r6_fps_limit"), 1);
}

#[test]
fn geracao_alegada_sem_confirmacao_do_servico_se_reconcilia() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.desfazer();
    // O serviço ofereceu a restauração e o agente a alega sem confirmação.
    p.fio.falha.set(Falha::Antes(1));
    let _ = p.passo();
    p.editar(|v| {
        v["sessoes"]["1"]["geracao"] = 1.into();
        v["sessoes"]["1"]["trabalho"] = ().into();
    });
    p.reiniciar_agente();
    p.passos(5);
    p.concluida();
}

#[test]
fn msi_restaura_sem_relatar_e_respeita_a_steam_aberta() {
    let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
    p.abrir_processos(&["steam.exe"]);
    let agora = p.fio.agora.get() + Duration::from_secs(61);
    let r = p.agente.passo(&p.estado, agora, true).unwrap();
    assert!(matches!(r, Controle::Bloqueado(m) if m.contains("steam.exe")));
    p.abrir_processos(&[]);
    let r = p.agente.passo(&p.estado, agora, true).unwrap();
    assert_eq!(r, Controle::Restaurado);
    p.conferir_original();
    assert_eq!(p.relatos(), 0);
}

// ── Resultado temporário, recuo e independência entre as partes ─────────────

impl Par {
    /// “Ligar de novo”: mesma geração, autonomia ativa.
    fn religar(&self) {
        self.fio
            .servico
            .borrow_mut()
            .atualizar_restauracao(self.geracao, false);
    }

    fn msi(&mut self) -> Controle {
        let agora = self.fio.agora.get() + Duration::from_secs(61);
        self.fio.agora.set(agora);
        self.agente.passo(&self.estado, agora, true).unwrap()
    }

    fn somente_leitura(&self, valor: bool) {
        let mut perm = std::fs::metadata(self.r6()).unwrap().permissions();
        perm.set_readonly(valor);
        std::fs::set_permissions(self.r6(), perm).unwrap();
    }

    fn login(&self) -> PathBuf {
        self.dir.0.join(r"Steam\config\loginusers.vdf")
    }

    /// Outra conta Steam (`…730`), com o próprio `localconfig.vdf`.
    fn outra_conta(&self) -> String {
        escrever(
            &self.dir.0.join(r"Steam\userdata\2\config\localconfig.vdf"),
            LOCALCONFIG,
        );
        LOGIN.replace("76561197960265729", "76561197960265730")
    }

    fn consultas(&self) -> usize {
        self.fio
            .trocas
            .borrow()
            .iter()
            .filter(|(r, _)| matches!(r, Requisicao::AgenteConsultar { .. }))
            .count()
    }

    fn falha(&self, setting: &str) -> Option<FalhaJogo> {
        self.fio
            .servico
            .borrow()
            .sessoes
            .get(&cliente("A", self.fio.sessao.get()))?
            .falhas_jogo
            .iter()
            .find(|(d, _)| d.setting.codigo() == setting)
            .map(|(_, f)| f.clone())
    }

    fn sem_recusada_no_historico(&self) {
        for e in self.historico() {
            assert!(!e.descricao.contains("recusada"), "{e:?}");
        }
    }

    fn foto(&self) -> [usize; 5] {
        [
            self.relatos(),
            self.historico().len(),
            self.usuarios.gravacoes.get() as usize,
            self.windows.gravacoes.get(),
            self.gravador.gravacoes.get(),
        ]
    }

    /// No ritmo real do laço (2 s): nenhum relato, histórico ou gravação de
    /// usuarios.json a mais, e consultas em recuo.
    fn quieto(&mut self, passos: usize) {
        let antes = self.foto();
        let consultas = self.consultas();
        for _ in 0..passos {
            let _ = self.passo_em(Duration::from_secs(2));
        }
        assert_eq!(self.foto(), antes);
        let feitas = self.consultas() - consultas;
        assert!(feitas <= passos * 2 / 60 + 4, "{feitas} consultas");
    }

    fn curtos(&mut self, n: usize) {
        for _ in 0..n {
            self.passo_em(Duration::from_secs(2)).unwrap();
        }
    }

    fn efetivos(&self) -> usize {
        self.fio
            .servico
            .borrow()
            .limites_no_jogo_efetivos(Some("A"))
            .len()
    }

    /// O jogo grava outra linha do arquivo entre a leitura e a gravação do agente.
    fn jogo_grava_no_meio(&self) {
        let r6 = self.r6();
        *self.gravador.antes.borrow_mut() = Some(Box::new(move || {
            let t = std::fs::read_to_string(&r6).unwrap();
            std::fs::write(&r6, t.replace("VSync=0", "VSync=1")).unwrap();
        }));
    }
}

#[test]
fn jogo_que_grava_durante_a_restauracao_deixa_pendente_e_retoma() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.jogo_grava_no_meio();
    p.desfazer();
    p.passo().unwrap();
    assert!(p.r6_texto().contains("FPSLimit=141"));
    assert!(p.pendente());
    assert_eq!(p.json()["jogo"]["arquivos"][0]["geracao"], 0);
    assert_eq!(
        p.falha("r6_fps_limit").unwrap().status,
        StatusMudanca::Pendente
    );
    p.passos(3);
    assert_eq!(p.r6_texto(), R6_INI.replace("VSync=0", "VSync=1"));
    assert!(!p.pendente());
    assert_eq!(p.restauradas("r6_fps_limit"), 1);
    p.sem_recusa();
    p.sem_recusada_no_historico();
    p.estavel();
}

#[test]
fn jogo_que_grava_durante_o_msi_bloqueia() {
    let mut p = Par::com(&[R6]);
    p.jogo_grava_no_meio();
    assert!(matches!(p.msi(), Controle::Bloqueado(_)));
    assert!(p.r6_texto().contains("FPSLimit=141"));
    assert_eq!(p.msi(), Controle::Restaurado);
    assert!(p.r6_texto().contains("FPSLimit=60"));
}

#[test]
fn somente_leitura_fica_pendente_e_retoma_ao_desmarcar() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.somente_leitura(true);
    p.desfazer();
    p.passos(2);
    assert_eq!(p.dvr(), ValorUsuario::Dword(1));
    assert!(p.r6_texto().contains("FPSLimit=141"));
    let pendente = p.pendente();
    let msi = p.msi();
    let f = p.falha("r6_fps_limit");
    if pendente {
        p.quieto(300);
    }
    p.somente_leitura(false);
    assert!(pendente);
    assert!(matches!(msi, Controle::Bloqueado(_)), "{msi:?}");
    let f = f.unwrap();
    assert_eq!(f.status, StatusMudanca::Pendente);
    assert_eq!(f.motivo, Some(MotivoNaoAplicada::ArquivoSomenteLeitura));
    p.sem_recusada_no_historico();
    p.curtos(3);
    p.sem_recusa();
    p.concluida();
    p.estavel();
}

#[test]
fn conta_steam_ambigua_fica_pendente_e_retoma() {
    let mut p = Par::com(&[CAPTURA, SOURCE2]);
    let outra = p.outra_conta();
    let conta = outra.split_once('{').unwrap().1;
    let ambiguo = format!("{}{conta}", LOGIN.trim_end().trim_end_matches('}'));
    escrever(&p.login(), &ambiguo);
    p.desfazer();
    p.passos(3);
    assert_eq!(p.dvr(), ValorUsuario::Dword(1));
    assert_ne!(p.steam_texto(), LOCALCONFIG);
    assert!(p.pendente());
    p.quieto(200);
    let msi = p.msi();
    assert!(matches!(msi, Controle::Bloqueado(_)), "{msi:?}");
    escrever(&p.login(), LOGIN);
    p.curtos(3);
    p.sem_recusa();
    p.concluida();
    p.estavel();
}

#[test]
fn arquivo_ausente_nao_conta_como_restaurado() {
    let mut p = Par::com(&[CAPTURA, R6]);
    let texto = p.r6_texto();
    std::fs::remove_file(p.r6()).unwrap();
    p.desfazer();
    p.passos(3);
    assert!(p.pendente());
    assert!(matches!(p.msi(), Controle::Bloqueado(_)));
    escrever(&p.r6(), &texto);
    p.passos(3);
    p.concluida();
}

#[test]
fn primeira_gravacao_interrompida_e_ilegivel_nao_conta_como_restaurada() {
    let mut p = Par::com(&[]);
    p.aceitar(R6);
    p.gravador.queda.set(true);
    assert!(catch_unwind(AssertUnwindSafe(|| p.passo())).is_err());
    p.gravador.queda.set(false);
    p.reiniciar_agente();
    let texto = p.r6_texto();
    assert!(texto.contains("FPSLimit=141"));
    std::fs::remove_file(p.r6()).unwrap();
    p.desfazer();
    p.passos(3);
    assert!(p.pendente());
    assert!(matches!(p.msi(), Controle::Bloqueado(_)));
    escrever(&p.r6(), &texto);
    p.passos(4);
    p.concluida();
}

#[test]
fn terceiro_entre_cs2_e_dota_nao_perde_nem_e_recusado() {
    for antes_da_segunda in [false, true] {
        let mut p = Par::com(&[SOURCE2]);
        let (caminho, terceiro) = (p.localconfig(), p.gravador.antes.clone());
        let escrita = move || {
            let t = std::fs::read_to_string(&caminho).unwrap();
            std::fs::write(&caminho, t.replace("\"UserLocal", "// x\n\"UserLocal")).unwrap();
        };
        *p.gravador.depois.borrow_mut() = Some(Box::new(move || {
            if antes_da_segunda {
                // Só muda quando o agente já preparou a segunda gravação.
                *terceiro.borrow_mut() = Some(Box::new(escrita));
            } else {
                escrita();
            }
        }));
        p.desfazer();
        p.passo().unwrap();
        assert!(p.steam_texto().contains("+fps_max 141"), "um ainda falta");
        assert!(p.pendente());
        p.passos(3);
        assert!(!p.steam_texto().contains("+fps_max"));
        assert!(p.steam_texto().starts_with("// x"), "escrita alheia fica");
        assert!(!p.pendente());
        p.sem_recusa();
        p.sem_recusada_no_historico();
        assert_eq!(p.restauradas("cs2_fps_max"), 1);
        assert_eq!(p.restauradas("dota2_fps_max"), 1);
        p.estavel();
    }
}

#[test]
fn jogo_aberto_nao_vira_laco_quente_e_reage_ao_fechar() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.abrir_processos(&["RainbowSix.exe"]);
    p.desfazer();
    p.passo().unwrap();
    assert!((1..=2).contains(&p.relatos()));
    p.quieto(600);
    assert!(p.pendente());
    p.abrir_processos(&[]);
    p.curtos(2);
    p.sem_recusa();
    p.concluida();
    p.estavel();
}

#[test]
fn escrita_do_windows_que_falha_recua_e_nao_segura_o_jogo() {
    let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
    p.windows.falhar.set(true);
    p.desfazer();
    p.passo().unwrap();
    assert_eq!(p.r6_texto(), R6_INI, "o arquivo do jogo volta");
    assert_eq!(p.steam_texto(), LOCALCONFIG);
    p.passos(2);
    p.quieto(600);
    assert!(p.pendente());
    assert_eq!(p.restauradas("r6_fps_limit"), 1);
    // O serviço reiniciado volta a conhecer o adiamento, uma vez.
    let relatos = p.relatos();
    p.reiniciar_servico();
    p.passos(3);
    assert!(p.relatos() - relatos <= 2);
    assert!(p.relatos() > relatos);
    p.quieto(200);
    p.windows.falhar.set(false);
    for _ in 0..70 {
        let _ = p.passo_em(Duration::from_secs(2));
    }
    p.concluida();
    p.estavel();
}

#[test]
fn travado_com_windows_pendente_nao_repete_o_relato() {
    let mut p = Par::com(&[CAPTURA, R6]);
    escrever(&p.r6(), &R6_INI.replace("=60", "=90"));
    p.windows.falhar.set(true);
    p.desfazer();
    p.passos(3);
    p.quieto(300);
    p.sem_recusada_no_historico();
    assert!(p.pendente());
    p.windows.falhar.set(false);
    p.passos(3);
    p.sem_recusa();
    assert!(!p.pendente());
    assert_eq!(p.dvr(), ValorUsuario::Dword(1));
    assert!(p.r6_texto().contains("FPSLimit=90"), "escolha preservada");
    p.estavel();
}

#[test]
fn arquivo_que_muda_com_o_mesmo_adiamento_nao_gera_relato() {
    let mut p = Par::com(&[CAPTURA, SOURCE2]);
    p.abrir_processos(&["steam.exe"]);
    p.desfazer();
    p.passos(3);
    let antes = p.foto();
    for i in 0..10 {
        let t = p.steam_texto();
        escrever(&p.localconfig(), &format!("// {i}\n{t}"));
        p.passos(1);
    }
    assert_eq!(p.foto(), antes);
    p.abrir_processos(&[]);
    p.passos(3);
    assert!(!p.pendente());
    assert!(!p.steam_texto().contains("+fps_max"));
}

#[test]
fn novo_logon_depois_de_reaplicar_nao_registra_recusa_nem_zera_o_limite() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.desfazer();
    p.passos(3);
    p.concluida();
    p.religar();
    p.passos(4);
    p.conferir_aplicado(&[CAPTURA, R6]);
    let efetivos = p.efetivos();
    assert!(efetivos > 0);
    let gravacoes = (p.windows.gravacoes.get(), p.gravador.gravacoes.get());

    // A sessão anterior sai do serviço; o logon seguinte tem outro ID.
    p.fio.servico.borrow_mut().sessoes.clear();
    p.fio.sessao.set(2);
    p.reiniciar_agente();
    for _ in 0..6 {
        p.passo_em(Duration::from_secs(5)).unwrap();
        assert_eq!(p.efetivos(), efetivos);
        assert_eq!(p.falha("r6_fps_limit"), None);
    }
    p.sem_recusa();
    p.sem_recusada_no_historico();
    assert!(!p.pendente());
    p.conferir_aplicado(&[CAPTURA, R6]);
    assert_eq!(
        (p.windows.gravacoes.get(), p.gravador.gravacoes.get()),
        gravacoes
    );
}

#[test]
fn servico_que_volta_com_geracao_zero_nao_gera_recusa_nem_falsa_restauracao() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.desfazer();
    p.desfazer();
    p.passos(3);
    p.concluida();
    p.religar();
    p.passos(4);
    p.conferir_aplicado(&[CAPTURA, R6]);

    // Estado do serviço perdido: a contagem de gerações recomeça.
    p.geracao = 0;
    p.reiniciar_servico();
    p.passos(4);
    p.conferir_aplicado(&[CAPTURA, R6]);
    p.sem_recusada_no_historico();
    assert_eq!(p.json()["sessoes"]["1"]["geracao"], 0);

    // Um novo “Desfazer tudo” devolve de fato o que está aplicado.
    p.desfazer();
    p.passos(3);
    p.concluida();
    p.sem_recusada_no_historico();
    p.estavel();
}

#[test]
fn cadeia_de_hash_precisa_comecar_no_hash_esperado() {
    let mut p = Par::com(&[SOURCE2]);
    p.desfazer();
    // O relato da parte do Windows não chega; o serviço fica com as duas tarefas.
    p.fio.falha.set(Falha::Antes(1));
    let _ = p.passo();
    let servico = p.fio.servico.borrow();
    let s = &servico.sessoes[&cliente("A", 1)];
    let tarefa = s.em_voo_jogo.as_ref().expect("tarefa de jogo");
    assert_eq!(tarefa.acoes.len(), 2);
    let catalogo = &servico.catalogo_jogo;
    let h = |c: char| c.to_string().repeat(64);
    let validar = |hashes: [(String, String); 2]| {
        let relato: Vec<ResultadoJogo> = tarefa
            .acoes
            .iter()
            .zip(hashes)
            .map(|(a, (antes, depois))| {
                let g = &s.gestao_jogo[&destino_core(a.destino(), catalogo).unwrap()];
                ResultadoJogo {
                    destino: a.destino().clone(),
                    status: StatusMudanca::Aplicada,
                    motivo: None,
                    antes: Some(valor_ipc(&g.esperado)),
                    depois: Some(valor_ipc(&g.antes)),
                    hash_antes: Some(antes),
                    hash_depois: Some(depois),
                    chaves_alteradas: vec![],
                }
            })
            .collect();
        validar_resultados_jogo(s, &relato, catalogo)
    };
    let esperado = hash_da_acao(&tarefa.acoes[0]).clone();
    // A ordem do relato não importa; a cadeia sai do hash esperado.
    assert!(validar([(esperado.clone(), h('b')), (h('b'), h('c'))]).is_ok());
    assert!(validar([(h('b'), h('c')), (esperado, h('b'))]).is_ok());
    // Elos que só se explicam um ao outro.
    assert!(validar([(h('a'), h('b')), (h('b'), h('a'))]).is_err());
    assert!(validar([(h('a'), h('b')), (h('b'), h('c'))]).is_err());
}

#[test]
fn jogo_pendente_nao_impede_o_windows_de_voltar_a_ser_ajustado() {
    for conta_trocada in [false, true] {
        let mut p = Par::com(&[CAPTURA, SOURCE2]);
        if conta_trocada {
            let outra = p.outra_conta();
            escrever(&p.login(), &outra);
        } else {
            p.abrir_processos(&["steam.exe"]);
        }
        p.desfazer();
        p.passos(4);
        assert_eq!(p.dvr(), ValorUsuario::Dword(1));
        assert!(p.pendente());
        p.quieto(100); // Pausado, nada é reaplicado.

        // Só o portão da Steam segue fechado: ela não é jogo para o Windows.
        p.religar();
        p.passos(4);
        assert_eq!(p.dvr(), ValorUsuario::Dword(0), "Windows reajustado");
        assert!(p.pendente(), "o jogo continua pendente");
        assert!(p.steam_texto().contains("+fps_max 141"));
        p.sem_recusa();
        p.sem_relato_misto();
        p.quieto(100);

        // Serviço e agente reiniciados não desfazem o que foi reaplicado.
        let gravacoes = p.windows.gravacoes.get();
        p.reiniciar_servico();
        p.religar();
        p.reiniciar_agente();
        p.passos(4);
        assert_eq!(p.windows.gravacoes.get(), gravacoes);
        assert_eq!(p.dvr(), ValorUsuario::Dword(0));
        assert!(p.pendente());

        // A pendência do jogo termina quando a conta volta ou a Steam fecha.
        p.definir_aceite(SOURCE2, false);
        // A outra conta, reajustada ao religar, volta sem esperar a primeira.
        p.passos(4);
        if conta_trocada {
            let outra = p.dir.0.join(r"Steam\userdata\2\config\localconfig.vdf");
            assert_eq!(std::fs::read_to_string(outra).unwrap(), LOCALCONFIG);
        }
        assert!(p.steam_texto().contains("+fps_max 141"));
        escrever(&p.login(), LOGIN);
        p.abrir_processos(&[]);
        p.passos(4);
        assert_eq!(p.steam_texto(), LOCALCONFIG);
        assert!(!p.pendente());
        assert_eq!(p.dvr(), ValorUsuario::Dword(0), "não desfaz o reajuste");
        p.sem_recusada_no_historico();

        // Desfazer de novo devolve o Windows reajustado.
        p.desfazer();
        p.passos(4);
        p.concluida();
    }
}

#[test]
fn ajuste_do_windows_que_sempre_falha_nao_segura_a_reversao_do_jogo() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.windows.falhar.set(true);
    p.definir_aceite(CAPTURA, false);
    p.definir_aceite(R6, false);
    p.passos(3);
    assert_eq!(p.dvr(), ValorUsuario::Dword(0), "o Windows segue falhando");
    assert_eq!(p.r6_texto(), R6_INI);
    p.sem_recusa();
    p.sem_relato_misto();
    p.windows.falhar.set(false);
    p.passos(3);
    p.conferir_original();
}

#[test]
fn arquivo_de_jogo_que_sempre_falha_nao_segura_o_windows() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.somente_leitura(true);
    p.definir_aceite(CAPTURA, false);
    p.definir_aceite(R6, false);
    p.passos(3);
    p.somente_leitura(false);
    assert_eq!(p.dvr(), ValorUsuario::Dword(1));
    assert!(p.r6_texto().contains("FPSLimit=141"));
    p.passos(3);
    p.conferir_original();
}

// ── Pendência por destino ───────────────────────────────────────────────────

/// Destino de jogo que não tem prazo para voltar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Preso {
    Ausente,
    SomenteLeitura,
    Link,
    ContaTrocada,
}

const PRESOS: [Preso; 4] = [
    Preso::Ausente,
    Preso::SomenteLeitura,
    Preso::Link,
    Preso::ContaTrocada,
];

impl Preso {
    /// A regra do destino preso e a do jogo que não pode esperar por ele.
    fn regras(self) -> (&'static str, &'static str) {
        match self {
            Self::ContaTrocada => (SOURCE2, R6),
            _ => (R6, SOURCE2),
        }
    }
}

impl Par {
    fn pasta_r6(&self) -> PathBuf {
        self.r6().parent().unwrap().to_path_buf()
    }

    /// Prende o destino e devolve o texto que ele tinha.
    fn prender_destino(&self, preso: Preso) -> String {
        match preso {
            Preso::Ausente => {
                let t = self.r6_texto();
                std::fs::remove_file(self.r6()).unwrap();
                t
            }
            Preso::SomenteLeitura => {
                self.somente_leitura(true);
                self.r6_texto()
            }
            Preso::Link => {
                let fora = self.dir.0.join("fora");
                std::fs::rename(self.pasta_r6(), &fora).unwrap();
                juncao(&self.pasta_r6(), &fora);
                self.r6_texto()
            }
            Preso::ContaTrocada => {
                let outra = self.outra_conta();
                escrever(&self.login(), &outra);
                self.steam_texto()
            }
        }
    }

    fn soltar_destino(&self, preso: Preso, texto: &str) {
        match preso {
            Preso::Ausente => escrever(&self.r6(), texto),
            Preso::SomenteLeitura => self.somente_leitura(false),
            Preso::Link => {
                std::fs::remove_dir(self.pasta_r6()).unwrap();
                std::fs::rename(self.dir.0.join("fora"), self.pasta_r6()).unwrap();
            }
            Preso::ContaTrocada => escrever(&self.login(), LOGIN),
        }
    }

    fn aplicado(&self, regra: &str) -> bool {
        match regra {
            R6 => std::fs::read_to_string(self.r6()).is_ok_and(|t| t.contains("FPSLimit=141")),
            SOURCE2 => self.steam_texto().matches("+fps_max 141").count() == 2,
            _ => self.dvr() == ValorUsuario::Dword(0),
        }
    }

    /// O destino preso não foi tocado.
    fn intocado(&self, preso: Preso, texto: &str) -> bool {
        match preso {
            Preso::Ausente => !self.r6().exists(),
            Preso::SomenteLeitura | Preso::Link => self.r6_texto() == texto,
            Preso::ContaTrocada => self.steam_texto() == texto,
        }
    }
}

#[test]
fn destino_preso_nao_segura_os_outros_jogos_nem_o_windows() {
    for preso in PRESOS {
        let (presa, livre) = preso.regras();
        let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
        let texto = p.prender_destino(preso);
        p.desfazer();
        p.passos(4);
        assert!(!p.aplicado(livre), "{preso:?}: o outro jogo volta");
        assert_eq!(p.dvr(), ValorUsuario::Dword(1));
        assert!(p.intocado(preso, &texto), "{preso:?}");
        assert!(p.pendente());
        p.quieto(100); // Pausado, nada é reaplicado.
        assert!(!p.aplicado(livre));

        p.religar();
        p.passos(5);
        assert!(p.aplicado(livre), "{preso:?}: o outro jogo é reaplicado");
        assert!(p.aplicado(CAPTURA));
        assert!(p.intocado(preso, &texto), "{preso:?}");
        assert!(p.pendente(), "{preso:?}: o preso continua pendente");
        p.sem_recusa();
        p.sem_relato_misto();
        p.sem_recusada_no_historico();
        p.quieto(200);

        // O pedido da pessoa sobre outro jogo também não espera.
        p.definir_aceite(livre, false);
        p.passos(4);
        assert!(!p.aplicado(livre), "{preso:?}");
        p.definir_aceite(livre, true);
        p.passos(4);
        assert!(p.aplicado(livre), "{preso:?}");
        assert!(p.intocado(preso, &texto) && p.pendente());

        // Solto, volta ao original e só então é reaplicado.
        let restauradas = p.restauradas("r6_fps_limit") + p.restauradas("cs2_fps_max");
        p.soltar_destino(preso, &texto);
        p.passos(6);
        assert!(!p.pendente(), "{preso:?}");
        assert_eq!(
            p.restauradas("r6_fps_limit") + p.restauradas("cs2_fps_max"),
            restauradas + 1,
            "{preso:?}"
        );
        assert!(p.aplicado(presa) && p.aplicado(livre) && p.aplicado(CAPTURA));
        p.sem_recusa();
        p.sem_recusada_no_historico();
        p.estavel();
    }
}

#[test]
fn destino_preso_nao_segura_os_outros_depois_de_reiniciar() {
    for preso in PRESOS {
        let (_, livre) = preso.regras();
        let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
        let texto = p.prender_destino(preso);
        p.desfazer();
        p.passos(4);
        p.reiniciar_servico();
        p.reiniciar_agente();
        p.religar();
        p.passos(6);
        assert!(p.aplicado(livre) && p.aplicado(CAPTURA), "{preso:?}");

        // O serviço que não sabe o que já foi reaplicado não o desfaz nem
        // deixa de atender o resto.
        for agente in [false, true] {
            let gravacoes = (p.windows.gravacoes.get(), p.gravador.gravacoes.get());
            p.reiniciar_servico();
            p.religar();
            if agente {
                p.reiniciar_agente();
            }
            p.passos(5);
            assert_eq!(
                (p.windows.gravacoes.get(), p.gravador.gravacoes.get()),
                gravacoes,
                "{preso:?}"
            );
            p.definir_aceite(livre, false);
            p.passos(5);
            assert!(!p.aplicado(livre), "{preso:?}");
            p.definir_aceite(livre, true);
            p.passos(5);
            assert!(p.aplicado(livre), "{preso:?}");
            // Só o agente esquece o que já foi combinado.
            p.reiniciar_agente();
            p.definir_aceite(livre, false);
            p.passos(6);
            assert!(!p.aplicado(livre), "{preso:?}");
            p.definir_aceite(livre, true);
            p.passos(5);
            assert!(p.aplicado(livre), "{preso:?}");
        }
        assert!(p.intocado(preso, &texto) && p.pendente(), "{preso:?}");
        p.sem_recusa();
        p.sem_recusada_no_historico();
        p.soltar_destino(preso, &texto);
        p.passos(6);
        assert!(!p.pendente());
        p.estavel();
    }
}

#[test]
fn jogo_novo_e_aplicado_e_a_reversao_dele_sobrevive_ao_fim_da_pendencia() {
    let mut p = Par::com(&[R6]);
    let texto = p.prender_destino(Preso::Ausente);
    p.desfazer();
    p.passos(3);
    p.religar();
    p.aceitar(SOURCE2);
    p.passos(4);
    assert!(p.aplicado(SOURCE2));
    assert!(p.pendente());
    // Steam aberta: a reversão pedida espera enquanto o R6 termina.
    p.abrir_processos(&["steam.exe"]);
    let destino = p.fio.servico.borrow().sessoes[&cliente("A", 1)]
        .gestao_jogo
        .keys()
        .find(|d| d.setting.codigo() == "cs2_fps_max")
        .map(destino_ipc)
        .unwrap();
    let r = p.fio.servico.borrow_mut().tratar(
        &cliente("A", 1),
        &Requisicao::ReverterConfigJogo { destino },
        p.fio.agora.get(),
        12,
    );
    assert_eq!(r, Some(Resposta::Ok));
    p.soltar_destino(Preso::Ausente, &texto);
    p.passos(5);
    assert!(!p.pendente());
    p.abrir_processos(&[]);
    p.passos(5);
    assert_eq!(p.steam_texto().matches("+fps_max 141").count(), 1);
    p.sem_recusa();
}

#[test]
fn msi_com_destino_preso_restaura_o_resto_e_diz_tudo_o_que_faltou() {
    for preso in PRESOS {
        let (_, livre) = preso.regras();
        let mut p = Par::com(&[CAPTURA, R6, SOURCE2]);
        let texto = p.prender_destino(preso);
        p.windows.falhar.set(true);
        let Controle::Bloqueado(m) = p.msi() else {
            panic!("{preso:?}")
        };
        let faltou = if preso == Preso::ContaTrocada {
            "cs2_fps_max"
        } else {
            "r6_fps_limit"
        };
        assert!(m.contains(faltou) && m.contains("GameDvr"), "{m}");
        assert!(!p.aplicado(livre) && p.intocado(preso, &texto));
        p.windows.falhar.set(false);
        assert!(matches!(p.msi(), Controle::Bloqueado(_)));
        assert_eq!(p.dvr(), ValorUsuario::Dword(1));
        p.soltar_destino(preso, &texto);
        assert_eq!(p.msi(), Controle::Restaurado);
        p.conferir_original();
    }
}

#[test]
fn ajuste_do_windows_travado_por_interrupcao_encerra_sem_sobrescrever() {
    for (operacao, geracao) in [("Aplicar", 0), ("Snapshot", 1)] {
        let mut p = Par::com(&[CAPTURA, R6]);
        p.desfazer();
        // Gravação interrompida; a pessoa mudou o valor antes da recuperação.
        p.editar(|v| {
            let d = &mut v["destinos"][0];
            let (antes, depois) = (d["snapshot"].clone(), d["esperado"].clone());
            let (anterior, pedido) = if operacao == "Aplicar" {
                (antes, depois)
            } else {
                (depois, antes)
            };
            d["intencao"] = serde_json::json!({
                "anterior": anterior, "pedido": pedido, "operacao": operacao,
                "geracao": geracao, "rollback": null, "sessao": 1, "tarefa": null,
            });
        });
        let da_pessoa = ValorUsuario::Ausente;
        p.windows.valores.borrow_mut().insert(
            DVR,
            ValorLido {
                valor: da_pessoa.clone(),
                ..dword(0)
            },
        );
        p.reiniciar_agente();
        p.passos(4);
        assert_eq!(p.dvr(), da_pessoa);
        assert!(!p.pendente(), "{operacao}: a pendência termina");
        assert_eq!(p.r6_texto(), R6_INI);
        assert_eq!(p.json()["destinos"][0]["travado"], true);
        let registros = p
            .historico()
            .iter()
            .filter(|e| {
                e.acao == AcaoHistorico::Restauracao
                    && e.setting.as_deref() == Some("gamedvr_captura_historica")
                    && e.descricao.contains("interrompida")
            })
            .count();
        assert_eq!(registros, 1, "{operacao}: registrado como travado");
        assert_eq!(p.restauradas("gamedvr_captura_historica"), 0);
        p.sem_recusa();
        p.estavel();

        // Religar e desfazer de novo continuam sem mexer no valor da pessoa.
        p.religar();
        p.passos(4);
        assert!(p.aplicado(R6));
        assert_eq!(p.dvr(), da_pessoa);
        p.reiniciar_servico();
        p.desfazer();
        p.passos(4);
        assert!(!p.pendente());
        assert_eq!(p.dvr(), da_pessoa);
        assert_eq!(p.r6_texto(), R6_INI);
        assert!(
            matches!(p.msi(), Controle::Bloqueado(m) if m.contains("GameDvr")),
            "o MSI diz que não voltou"
        );
        assert_eq!(p.dvr(), da_pessoa);

        // De volta ao original pela pessoa, não há mais o que dizer.
        p.windows.valores.borrow_mut().insert(DVR, dword(1));
        assert_eq!(p.msi(), Controle::Restaurado);
    }
}

#[test]
fn gravacao_do_windows_sem_releitura_nao_segura_os_jogos() {
    let mut p = Par::com(&[CAPTURA, R6]);
    p.windows.valores.borrow_mut().insert(
        SettingUsuario::MouseAceleracao,
        ValorLido {
            valor: ValorUsuario::Spi([0, 0, 0]),
            ..dword(0)
        },
    );
    p.passos(2);
    p.windows.sumir.set(true);
    p.desfazer();
    p.passos(4);
    assert_eq!(p.r6_texto(), R6_INI);
    assert_eq!(p.restauradas("r6_fps_limit"), 1);
    assert!(p.pendente());
    p.religar();
    p.passos(4);
    assert!(p.aplicado(R6));
    assert!(p.pendente());
    p.windows.sumir.set(false);
    p.windows.valores.borrow_mut().insert(DVR, dword(1));
    p.passos(6);
    assert!(!p.pendente());
    assert!(p.aplicado(R6) && p.aplicado(CAPTURA));
    p.sem_recusa();
    p.sem_relato_misto();
    p.estavel();
}

//! A campanha com `--sozinho`, do primeiro comando ao último logon.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::super::sozinho::{
    FOLGA, Fim, PRAZO_S, PcSozinho, Volta, continuar_com, iniciar_com, voltar_com, xml_tarefa,
};
use super::*;

/// A tarefa de logon e quem está na frente do [`PcFalso`].
#[derive(Default)]
pub(super) struct PcSo {
    tarefa: bool,
    criadas: u32,
    /// O Agendador recusa criar e remover.
    agendador_falha: bool,
    contagens: usize,
    /// Cancela a contagem de número tal.
    cancela: Option<usize>,
    /// Um programa segura o reinício.
    segura: bool,
    /// Reinícios pedidos ao Windows.
    reinicios: usize,
    /// O processo morre no meio da próxima medição (queda de energia).
    pub(super) morre: bool,
}

impl PcSozinho for PcFalso {
    fn criar_tarefa(&mut self) -> Result<(), String> {
        if self.so.agendador_falha {
            return Err("agendador recusou".into());
        }
        self.so.criadas += 1;
        self.so.tarefa = true;
        Ok(())
    }
    fn remover_tarefa(&mut self) -> Result<bool, String> {
        if self.so.agendador_falha {
            return Err("agendador recusou".into());
        }
        Ok(std::mem::take(&mut self.so.tarefa))
    }
    fn desfazer_ambiente(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn contagem(&mut self, _: &str) -> Result<(), String> {
        self.so.contagens += 1;
        if self.so.cancela == Some(self.so.contagens) {
            return Err("cancelado".into());
        }
        Ok(())
    }
    fn pedir_reinicio(&mut self) -> Result<(), String> {
        if self.so.segura {
            return Err("um programa segurou".into());
        }
        self.so.reinicios += 1;
        Ok(())
    }
    fn agora_s(&self) -> u64 {
        self.ligou_s + self.boot.ligado_ms / 1000
    }
}

impl Bancada {
    fn sozinha(&mut self, candidato: &str) -> Result<Fim, String> {
        let alvo = Alvo::descobrir(vec![candidato.to_owned()]);
        iniciar_com(&mut self.pc, &self.raiz, "c1".into(), &alvo, self.semente)
    }

    /// Um logon com a tarefa de pé.
    fn logon(&mut self) -> Result<Fim, String> {
        assert!(self.pc.so.tarefa, "sem tarefa, nada roda no logon");
        continuar_com(&mut self.pc, &self.raiz)
    }

    /// Reinicia e entra no Windows até algo que não seja outro reinício.
    fn logons(&mut self) -> Result<Fim, String> {
        for _ in 0..50 {
            self.pc.reiniciar();
            match self.logon() {
                Ok(Fim::Reiniciando) => {}
                r => return r,
            }
        }
        panic!("laço de reinícios");
    }

    /// Começa e segue até o boot em que o candidato vale, ainda sem medir.
    fn no_candidato(nome: &str, candidato: &str) -> Self {
        let mut b = Bancada::nova(nome);
        assert_eq!(b.sozinha(candidato), Ok(Fim::Reiniciando));
        loop {
            b.pc.reiniciar();
            if b.campanha().passo().unwrap().lado == candidato {
                return b;
            }
            assert_eq!(b.logon(), Ok(Fim::Reiniciando));
        }
    }

    /// Segue até pedir o último reinício, com o registro já no original.
    fn na_volta(nome: &str) -> Self {
        let mut b = Bancada::nova(nome);
        assert_eq!(b.sozinha("hags-1"), Ok(Fim::Reiniciando));
        while !matches!(b.campanha().etapa, Etapa::Voltando(_)) {
            b.pc.reiniciar();
            assert_eq!(b.logon(), Ok(Fim::Reiniciando));
        }
        b
    }

    /// O processo morre no meio da medição deste boot.
    fn morrer(&mut self) {
        self.pc.so.morre = true;
        let r = catch_unwind(AssertUnwindSafe(|| self.logon()));
        assert!(r.is_err());
    }

    /// A campanha parou por si: registro de volta, sem tarefa, e quem roda só
    /// precisa reiniciar e conferir.
    fn parou(&mut self) {
        assert!(!self.pc.so.tarefa);
        self.registro_igual();
        if ler(&self.raiz).unwrap().is_some() {
            self.pc.reiniciar();
            let v = voltar_com(&mut self.pc, &self.raiz);
            assert_eq!(v.campanha, Ok(Some(Andamento::Voltou(None))));
        }
        self.tudo_igual();
    }
}

#[test]
fn um_comando_leva_a_campanha_ate_o_fim() {
    // 8 boots na descoberta, mais 8 se houver o que confirmar, e um para
    // voltar ao original, a não ser que o último boot já seja da base.
    let igual: fn(&Efetivo, u32, &str) -> u32 = |_, _, _| 4096;
    for (frametime, reinicios, decisao) in [
        (igual, 9, "\nhags-1: fora"),
        (sem_hags_ganha, 16, "\nhags-1: PROMOVER"),
    ] {
        let mut b = Bancada::nova("so-inteira");
        b.pc.frametime = frametime;
        assert_eq!(b.sozinha("hags-1"), Ok(Fim::Reiniciando));
        let pasta = b.raiz.join("c1");
        assert_eq!(b.logons(), Ok(Fim::Acabou(pasta.clone(), Vec::new())));
        b.tudo_igual();
        let r = std::fs::read_to_string(pasta.join("relatorio.txt")).unwrap();
        assert!(r.contains(decisao), "{r}");
        let so = &b.pc.so;
        assert_eq!((so.reinicios, so.contagens), (reinicios, reinicios));
        assert_eq!((so.criadas, so.tarefa), (1, false));
        // Nada é medido nem conferido antes de o Windows assentar.
        let esperas = b.pc.esperas.iter().filter(|d| !d.is_zero());
        assert!(esperas.eq(&vec![Duration::from_secs(120); reinicios]));
    }
}

/// Todo arquivo de uma pasta, com o conteúdo.
fn conteudo(pasta: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut v = BTreeMap::new();
    for e in std::fs::read_dir(pasta).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            v.extend(conteudo(&p));
        } else {
            v.insert(p.clone(), std::fs::read(&p).unwrap());
        }
    }
    v
}

#[test]
fn confirmar_repete_a_descoberta_do_original() {
    let dx11 = "\n dx11: CONFIRMOU: melhora (estabilidade), de novo em frametime p99 -3.8";
    let sem_dx11 = "\n dx11: NÃO CONFIRMOU: melhora (estabilidade) só na descoberta";
    let vulkan = "\n vulkan: CONFIRMOU: piora (estabilidade), de novo\n";
    let sem_vulkan = "\n vulkan: NÃO CONFIRMOU: piora (estabilidade) só na descoberta";
    // O que os boots novos medem, e o que o relatório diz.
    type Caso = (fn(&Efetivo, u32, &str) -> u32, [&'static str; 3]);
    let casos: [Caso; 4] = [
        (hags_ganha_no_dx11, ["CONSULTAR", dx11, vulkan]),
        (
            |e, n, api| match api {
                "dx11" => hags_ganha_no_dx11(e, n, api),
                _ => 4096,
            },
            ["PROMOVER", dx11, sem_vulkan],
        ),
        (
            |e, n, api| match api {
                "vulkan" => hags_ganha_no_dx11(e, n, api),
                _ => 4096,
            },
            ["fora: piora", sem_dx11, vulkan],
        ),
        (|_, _, _| 4096, ["fora: sem ganho", sem_dx11, sem_vulkan]),
    ];
    for (frametime, [decisao, no_dx11, no_vulkan]) in casos {
        let mut b = Bancada::nova("so-confirmar");
        b.pc.frametime = hags_ganha_no_dx11;
        b.sozinha("hags-1").unwrap();
        assert!(matches!(b.logons(), Ok(Fim::Acabou(..))));
        let (c1, c2) = (b.raiz.join("c1"), b.raiz.join("c2"));
        let r = std::fs::read_to_string(c1.join("relatorio.txt")).unwrap();
        assert!(r.contains("\nhags-1: CONSULTAR"), "{r}");
        let descoberta = conteudo(&c1);

        // Outro dia e outro commit, com a mesma cena e as mesmas regras.
        b.pc.maquina.commit = "def5678".into();
        b.pc.frametime = frametime;
        (b.pc.so, b.pc.esperas) = (PcSo::default(), Vec::new());
        let alvo = Alvo::confirmar(&b.raiz, "c1").unwrap();
        let r = iniciar_com(&mut b.pc, &b.raiz, "c2".into(), &alvo, 7);
        assert_eq!(r, Ok(Fim::Reiniciando));
        assert_eq!(b.logons(), Ok(Fim::Acabou(c2.clone(), Vec::new())));
        b.tudo_igual();
        assert_eq!((b.pc.so.criadas, b.pc.so.tarefa), (1, false));
        assert!((8..=9).contains(&b.pc.so.reinicios));
        assert_eq!(conteudo(&c1), descoberta);

        let c: Campanha = ler_json(&c2.join("campanha.json")).unwrap().unwrap();
        assert_eq!((c.feitos, c.agenda.len()), (8, 8));
        assert!(c.agenda.iter().all(|p| p.fase == Fase::Confirmacao));
        assert_eq!(c.agenda.iter().filter(|p| p.lado == BASE).count(), 4);

        let r = std::fs::read_to_string(c2.join("relatorio.txt")).unwrap();
        for trecho in [
            "em boots novos, da descoberta c1\n",
            &format!("\nHAGS ligado contra HAGS desligado (o original contra o hags-1): {decisao}"),
            no_dx11,
            "\n dx12: nada a confirmar",
            no_vulkan,
        ] {
            assert!(r.contains(trecho), "{trecho}\n{r}");
        }
        // 4 × 4 boots de cada fase nas três APIs.
        assert_eq!(r.matches("descoberta (4 × 4 boots)").count(), 3);
        assert_eq!(r.matches("confirmação (4 × 4 boots)").count(), 3);
        // O veredito de “sem piora” é do candidato contra o original, nas
        // duas fases: o DX11 já tinha piorado na descoberta, e os boots novos
        // não desfazem isso. O que melhorou no Vulkan não entra.
        let linha = linha_sem_piora(&r);
        assert!(
            linha.starts_with(" sem piora: não (dx11: frametime p99 +"),
            "{linha}"
        );
        assert!(linha.ends_with(") — o hags-1 contra o original"), "{linha}");
        assert!(!linha.contains("vulkan"), "{linha}");
        assert!(matches!(c.sem_piora.get("hags-1"), Some(SemPiora::Nao(_))));
    }
}

#[test]
fn cancelar_qualquer_contagem_volta_ao_original() {
    for n in 1..=9 {
        let mut b = Bancada::nova("so-cancela");
        b.pc.so.cancela = Some(n);
        let e = match b.sozinha("hags-1") {
            Ok(_) => b.logons().unwrap_err(),
            Err(e) => e,
        };
        assert!(e.contains("cancelado"), "{e}");
        assert_eq!(b.pc.so.reinicios, n - 1);
        b.parou();
    }
}

#[test]
fn falha_no_meio_para_volta_e_tira_a_tarefa() {
    type Estraga = fn(&mut PcFalso);
    let casos: [(&str, Estraga, &str); 6] = [
        ("hags-1", |pc| pc.cai = true, "queda"),
        ("hags-1", |pc| pc.so.segura = true, "um programa segurou"),
        (
            "hags-1",
            |pc| pc.maquina.driver = "999.99".into(),
            "driver 621.40 → 999.99",
        ),
        (
            "hags-1",
            |pc| {
                let r = &mut pc.registro;
                r.gravar_dword(Raiz::Hklm, VIDEO, "HwSchMode", 2).unwrap();
            },
            "mudou fora do kit",
        ),
        ("hags-1", |pc| pc.vale.hags = Some(true), "não pegou"),
        ("vbs-0", |pc| pc.instalar("Riot Vanguard"), "Riot Vanguard"),
    ];
    for (candidato, estraga, motivo) in casos {
        let mut b = Bancada::no_candidato("so-falha", candidato);
        let antes = b.pc.so.reinicios;
        estraga(&mut b.pc);
        let e = b.logon().unwrap_err();
        assert!(e.contains(motivo), "{e}");
        assert_eq!(b.pc.so.reinicios, antes);
        // O original só vale no próximo boot, e quem roda precisa saber.
        if candidato == "vbs-0" {
            assert!(
                e.contains("a proteção segue desligada neste PC (VBS"),
                "{e}"
            );
        }
        b.parou();
    }

    // No último boot, com outro programa mexendo no original.
    let mut b = Bancada::na_volta("so-falha-fim");
    let r = &mut b.pc.registro;
    r.gravar_dword(Raiz::Hklm, VIDEO, "HwSchMode", 1).unwrap();
    b.pc.reiniciar();
    let e = b.logon().unwrap_err();
    assert!(e.contains("não voltou a valer"), "{e}");
    b.parou();
}

#[test]
fn volta_que_falha_avisa_e_ainda_tira_a_tarefa() {
    let mut b = Bancada::no_candidato("so-volta-falha", "vbs-0");
    b.pc.cai = true;
    b.pc.registro.quebrado = Some(VBS);
    let e = b.logon().unwrap_err();
    assert!(e.contains("ATENÇÃO: o registro não voltou"), "{e}");
    assert!(!b.pc.so.tarefa);
    b.pc.registro.quebrado = None;
    b.voltar_e_conferir();

    // Nem com a tarefa presa a campanha segue depois de um `voltar`.
    let mut b = Bancada::no_candidato("so-volta-presa", "vbs-0");
    (b.pc.registro.quebrado, b.pc.so.agendador_falha) = (Some(VBS), true);
    let v = voltar_com(&mut b.pc, &b.raiz);
    assert!(v.campanha.is_err() && v.tarefa.is_err());
    (b.pc.registro.quebrado, b.pc.so.agendador_falha) = (None, false);
    assert!(b.logon().unwrap_err().contains("sem o kit pedir"));
    b.parou();
}

#[test]
fn reinicio_que_o_kit_nao_pediu_para_a_campanha() {
    type Acontece = fn(&mut Bancada);
    let casos: [(&str, Acontece); 4] = [
        // A energia cai com o boot sendo medido.
        ("queda", |b| {
            b.morrer();
            b.pc.cair();
        }),
        // Tela azul antes do logon, ou o modo de segurança no meio...
        ("outro-boot", |b| b.pc.reiniciar()),
        // ... com o `voltar.reg` importado nele.
        ("voltar-reg", |b| {
            b.pc.registro = b.antes.0.clone();
            b.pc.reiniciar();
        }),
        // Saiu da conta e entrou de novo, sem reiniciar.
        ("logoff", Bancada::morrer),
    ];
    for (nome, acontece) in casos {
        let mut b = Bancada::no_candidato(&format!("so-{nome}"), "hags-1");
        let (feitos, reinicios) = (b.campanha().feitos, b.pc.so.reinicios);
        acontece(&mut b);
        let e = b.logon().unwrap_err();
        assert!(e.contains("sem o kit pedir"), "{nome}: {e}");
        assert_eq!(b.pc.so.reinicios, reinicios);
        if let Some(c) = ler(&b.raiz).unwrap() {
            assert_eq!(c.feitos, feitos);
        }
        b.parou();
    }
}

#[test]
fn reinicio_barrado_vence_em_poucos_minutos() {
    const DIAS: i64 = 3 * 24 * 3600;
    let prazo = PRAZO_S as i64;
    // O boot começa tarde: o pedido ficou no disco e só depois alguém
    // reiniciou. Ou o relógio mudou, e não dá para saber.
    let atrasar = |b: &mut Bancada, s: i64| {
        b.pc.reiniciar();
        b.pc.ligou_s = b.pc.ligou_s.checked_add_signed(s).unwrap();
        b.logon()
    };
    for (atraso, vale) in [
        (prazo - 90, true),
        (prazo, false),
        (DIAS, false),
        (-DIAS, false),
    ] {
        let mut b = Bancada::nova("so-prazo");
        b.sozinha("hags-1").unwrap();
        let r = atrasar(&mut b, atraso);
        if vale {
            assert_eq!(r, Ok(Fim::Reiniciando));
            assert!(matches!(b.logons(), Ok(Fim::Acabou(..))));
            continue;
        }
        let e = r.unwrap_err();
        assert!(e.contains("não aconteceu em até 5 min"), "{e}");
        assert_eq!(b.pc.so.reinicios, 1);
        assert!(b.pc.esperas.is_empty(), "nada é medido");
        b.parou();
    }

    // O último só confere o original: termina a qualquer hora.
    let mut b = Bancada::na_volta("so-prazo-fim");
    assert!(matches!(atrasar(&mut b, DIAS), Ok(Fim::Acabou(_, a)) if a.is_empty()));
    b.tudo_igual();
}

#[test]
fn logon_atrasado_pede_outro_boot_ate_o_teto() {
    let atrasado = |b: &mut Bancada| {
        b.pc.reiniciar();
        b.pc.boot.ligado_ms = (LIMITE_S + 60) * 1000;
        b.logon()
    };
    let mut b = Bancada::nova("so-atraso");
    b.sozinha("hags-1").unwrap();
    assert_eq!(atrasado(&mut b), Ok(Fim::Reiniciando));
    assert_eq!(b.campanha().feitos, 0);
    assert!(matches!(b.logons(), Ok(Fim::Acabou(_, a)) if a.is_empty()));
    assert_eq!(b.pc.so.reinicios, 10);
    b.tudo_igual();

    let mut b = Bancada::nova("so-teto");
    b.sozinha("hags-1").unwrap();
    let e = (0..50).find_map(|_| atrasado(&mut b).err()).unwrap();
    assert!(e.contains("teto de 12 reinícios"), "{e}");
    assert_eq!(b.pc.so.reinicios, 9 + FOLGA);
    b.parou();
}

#[test]
fn tarefa_que_sobrou_so_se_remove() {
    // Sem campanha.
    let mut b = Bancada::nova("so-sobra");
    b.pc.so.tarefa = true;
    assert_eq!(b.logon(), Ok(Fim::Sobra));
    assert!(!b.pc.so.tarefa);

    // Com uma campanha comum, que é de quem roda.
    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    let (c, registro) = (b.campanha(), b.pc.registro.valores.clone());
    b.pc.so.tarefa = true;
    assert_eq!(b.logon(), Ok(Fim::Sobra));
    assert_eq!((b.campanha(), &b.pc.registro.valores), (c, &registro));
    assert!(!b.pc.so.tarefa);

    // Com a campanha ilegível, também não fica.
    std::fs::write(arquivo(&b.raiz), "{").unwrap();
    b.pc.so.tarefa = true;
    assert!(b.logon().unwrap_err().contains("voltar.reg"));
    assert!(!b.pc.so.tarefa);
    assert_eq!(b.pc.so.reinicios, 0);
}

#[test]
fn agendador_que_recusa_nao_prende_o_pc() {
    // Sem a tarefa, nada é gravado.
    let mut b = Bancada::nova("so-recusa");
    (b.pc.registro.quebrado, b.pc.so.agendador_falha) = (Some(VBS), true);
    let e = b.sozinha("vbs-0").unwrap_err();
    assert!(e.contains("parou: agendador recusou"), "{e}");
    assert_eq!(b.pc.so.reinicios, 0);
    b.tudo_igual();

    // A tarefa que não sai no fim vira aviso, e o logon seguinte a tira.
    let mut b = Bancada::na_volta("so-aviso");
    b.pc.so.agendador_falha = true;
    let r = b.logons();
    assert!(
        matches!(&r, Ok(Fim::Acabou(_, a)) if a[0].contains("não saiu")),
        "{r:?}"
    );
    b.tudo_igual();
    b.pc.so.agendador_falha = false;
    assert_eq!(b.logons(), Ok(Fim::Sobra));

    // A que não sai ao parar não mede nem reinicia mais: só confere a volta.
    let mut b = Bancada::no_candidato("so-presa", "hags-1");
    (b.pc.so.agendador_falha, b.pc.cai) = (true, true);
    let e = b.logon().unwrap_err();
    assert!(e.contains("não reinicia mais nada"), "{e}");
    b.pc.so.agendador_falha = false;
    let reinicios = b.pc.so.reinicios;
    assert!(matches!(b.logons(), Ok(Fim::Acabou(..))));
    assert_eq!((b.pc.so.reinicios, b.pc.so.tarefa), (reinicios, false));
    b.tudo_igual();
}

#[test]
fn voltar_para_a_campanha_em_qualquer_ponto() {
    for boots in 0..=8 {
        let mut b = Bancada::nova("so-voltar");
        b.sozinha("hags-1").unwrap();
        for _ in 0..boots {
            b.pc.reiniciar();
            b.logon().unwrap();
        }
        // Uma segunda não passa por cima nem tira a tarefa da primeira.
        assert!(b.sozinha("hags-1").unwrap_err().contains("já há uma"));
        assert!(b.pc.so.tarefa);
        let Volta { campanha, tarefa } = voltar_com(&mut b.pc, &b.raiz);
        assert!(campanha.unwrap().is_some());
        assert_eq!(tarefa, Ok(true));
        b.parou();
    }
    // Só a tarefa, sem campanha.
    let mut b = Bancada::nova("so-voltar-tarefa");
    b.pc.so.tarefa = true;
    let v = voltar_com(&mut b.pc, &b.raiz);
    assert_eq!((v.campanha, v.tarefa), (Ok(None), Ok(true)));
}

#[test]
fn voltar_em_outra_janela_pede_a_parada_e_espera() {
    let mut b = Bancada::no_candidato("so-parar", "hags-1");
    let rodando = vez::pegar(&b.raiz).unwrap();
    // A campanha não solta a vez: o `voltar` desiste sem mexer em nada, mas o
    // pedido fica.
    let e = vez::assumir(&b.raiz, Duration::ZERO).unwrap_err();
    assert!(e.contains("feche a janela"), "{e}");
    assert!(b.logon().unwrap_err().contains("parada pedida"));
    assert!(!vez::parada_pedida(&b.raiz));
    drop(rodando);
    drop(vez::assumir(&b.raiz, Duration::ZERO).unwrap());
    assert!(!vez::parada_pedida(&b.raiz));
    b.parou();
}

#[test]
fn tarefa_usa_a_sessao_de_quem_entrou_e_vence() {
    let exe = Path::new(r"D:\a & b\<c>\nvt-medir.exe");
    let t = xml_tarefa("S-1-5-21-1-2-3-1001", exe, 1_835_481_599);
    for trecho in [
        "<LogonTrigger>",
        "<LogonType>InteractiveToken</LogonType>",
        "<RunLevel>HighestAvailable</RunLevel>",
        "<EndBoundary>2028-02-29T23:59:59Z</EndBoundary>",
        "<DeleteExpiredTaskAfter>PT0S</DeleteExpiredTaskAfter>",
        r"<Command>D:\a &amp; b\&lt;c&gt;\nvt-medir.exe</Command>",
        "<Arguments>reinicio continuar --sozinho</Arguments>",
    ] {
        assert!(t.contains(trecho), "{trecho}");
    }
    assert_eq!(t.matches("<UserId>S-1-5-21-1-2-3-1001</UserId>").count(), 2);
}

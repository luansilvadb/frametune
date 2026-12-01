//! "Desfazer tudo" com erro (P03), religar (P18) e reset externo (P23).

use std::time::{Duration, Instant};

use nvt_drs::ProfileRef;
use nvt_engine::{DriverFalso, JogoEntrada, Portao, ProcessosFalsos};
use nvt_ipc::{Requisicao, Resposta};

use crate::nucleo::{Config, EstadoServico, Nucleo};
use crate::teste_util::DirTemp;

const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;
const LIMITE: u32 = 0x1083_5002;
const BASE: ProfileRef = ProfileRef::Base;

fn seg(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn jogo_ref() -> ProfileRef {
    ProfileRef::Named("Jogo".into())
}

fn driver() -> DriverFalso {
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    d.adicionar_perfil_predefinido("Jogo", &["jogo.exe"], &[]);
    d
}

fn nucleo_com<'a>(
    d: &DriverFalso,
    dir: &DirTemp,
    p: Portao,
    t: Instant,
) -> Nucleo<'a, DriverFalso> {
    let d = d.clone();
    Nucleo::novo_com_portao(
        Box::new(move || Ok(d.clone())),
        Box::new(|| {
            let mut j = JogoEntrada::new("Jogo", "jogo.exe");
            j.dlss = Some(nvt_core::Versao::new(310, 6, 0, 0));
            vec![j]
        }),
        Box::new(|| None),
        Some(dir.0.clone()),
        Config::default(),
        t,
        p,
    )
    .expect("núcleo")
}

fn nucleo<'a>(d: &DriverFalso, dir: &DirTemp, t: Instant) -> Nucleo<'a, DriverFalso> {
    nucleo_com(d, dir, Portao::new(ProcessosFalsos::default()), t)
}

struct Cena {
    d: DriverFalso,
    dir: DirTemp,
    t: Instant,
}

fn cena() -> Cena {
    Cena {
        d: driver(),
        dir: DirTemp::novo("desfazer"),
        t: Instant::now(),
    }
}

impl Cena {
    fn iniciado<'a>(&self) -> Nucleo<'a, DriverFalso> {
        let mut n = nucleo(&self.d, &self.dir, self.t);
        n.iniciar(self.t);
        assert_eq!(self.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
        assert_eq!(self.d.valor(&jogo_ref(), PRESET), Some(5));
        n
    }
    fn escritas(&self) -> (usize, usize) {
        (self.d.gravacoes(), self.d.salvamentos())
    }
}

// ── P03 ───────────────────────────────────────────────────────────────────

/// A pendência por erro nunca é esquecida: depois das tentativas rápidas
/// continua no intervalo de verificação, sobrevive ao reinício e conclui.
#[test]
fn p03_pendencia_por_erro_nunca_e_esquecida() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.falhar_perfil(Some("Jogo"));
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_APP), "o resto voltou");
    let mut t = c.t;
    for _ in 0..6 {
        t += seg(15);
        n.tick(t);
    }
    let salvo = EstadoServico::carregar(Some(&c.dir.0));
    assert!(salvo.restauracao_pendente_desde_unix.is_some());
    drop(n);
    let mut n = nucleo(&c.d, &c.dir, t);
    n.iniciar(t);
    assert!(n.pendente().is_some());
    c.d.falhar_perfil(None);
    assert_eq!(c.d.valor(&jogo_ref(), PRESET), Some(5));
    t += seg(10 * 60);
    n.tick(t);
    assert_eq!(c.d.valor(&jogo_ref(), PRESET), None);
    assert!(n.pendente().is_none());
    assert!(n.servico().autonomia_pausada);
}

fn estado(n: &mut Nucleo<'_, DriverFalso>, t: Instant) -> nvt_ipc::Estado {
    match n.tratar(Requisicao::ObterEstado, t) {
        Resposta::Estado(e) => e,
        outra => panic!("esperava estado, veio {outra:?}"),
    }
}

/// A resposta e o estado dizem parcial, com quantidade e motivo, inclusive
/// depois de reiniciar.
#[test]
fn p03_resposta_e_estado_dizem_parcial_com_quantidade_e_motivo() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.falhar_gravacao_de(&[PRESET]);
    let Resposta::Restauracao {
        adiada: None,
        falha: Some(f),
    } = n.tratar(Requisicao::RestaurarOriginal, c.t)
    else {
        panic!("esperava restauração parcial");
    };
    assert!(f.desfeitos > 0);
    assert_eq!((f.falhas, f.tentativas, f.esgotada), (1, 1, false));
    assert!(
        f.motivo.contains("Jogo") && f.motivo.contains("falha simulada"),
        "{}",
        f.motivo
    );
    drop(n);
    let mut n = nucleo(&c.d, &c.dir, c.t);
    let e = estado(&mut n, c.t);
    assert_eq!(e.motivo_pausa, Some(nvt_ipc::MotivoPausa::Desfazer));
    assert_eq!(e.restauracao.unwrap().falha, Some(f));
    assert!(
        e.avisos
            .iter()
            .any(|a| a.codigo == nvt_ipc::codigo_aviso::RESTAURACAO_INCOMPLETA)
    );

    c.d.falhar_gravacao_de(&[]);
    n.tick(c.t + seg(15));
    let e = estado(&mut n, c.t + seg(15));
    assert_eq!(e.restauracao, None);
    assert!(e.autonomia_pausada);
    assert_eq!(c.d.valor(&jogo_ref(), PRESET), None);
}

/// Tentativas rápidas a cada 15 s; depois, só no intervalo de verificação. E
/// aí "Aplicar agora" cancela e religa, com os originais guardados.
#[test]
fn p03_esgotadas_as_rapidas_aplicar_agora_cancela_e_religa() {
    let c = cena();
    c.d.mudar_pelo_usuario(&jogo_ref(), PRESET, 3);
    let mut n = c.iniciado();
    c.d.falhar_gravacao_de(&[PRESET]);
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    for k in 1..=2 {
        let r = n.tratar(Requisicao::AplicarAgora, c.t + seg(15 * k - 1));
        assert!(matches!(r, Resposta::Erro { .. }), "{k}: {r:?}");
        n.tick(c.t + seg(15 * k));
    }
    let t = c.t + seg(30);
    let f = n.servico().restauracao_falha.clone().unwrap();
    assert_eq!((f.tentativas, f.esgotada), (3, true));
    assert_eq!(n.proxima_reavaliacao(), Some(t + seg(600)));
    n.tick(t + seg(599));
    assert_eq!(n.pendente().unwrap().tentativas, 3);
    n.tick(t + seg(600));
    assert_eq!(n.pendente().unwrap().tentativas, 4);

    c.d.falhar_gravacao_de(&[]);
    let t = t + seg(601);
    let r = n.tratar(Requisicao::AplicarAgora, t);
    assert!(
        matches!(&r, Resposta::Plano(p) if p.adiada.is_none()),
        "{r:?}"
    );
    assert!(n.pendente().is_none());
    assert!(!n.servico().autonomia_pausada);
    let salvo = EstadoServico::carregar(Some(&c.dir.0));
    assert_eq!(salvo.restauracao_pendente_desde_unix, None);
    assert_eq!(salvo.restauracao_falha, None);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
    // O original continua guardado: desfazer de novo volta ao da pessoa.
    let _ = n.tratar(Requisicao::RestaurarOriginal, t);
    assert_eq!(c.d.valor(&jogo_ref(), PRESET), Some(3));
}

/// Sem driver: religar também cancela a que esgotou as tentativas.
#[test]
fn p03_sem_driver_religar_cancela_a_esgotada() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.falhar_gravacao_de(&[PRESET]);
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    for k in 1..=2 {
        n.tick(c.t + seg(15 * k));
    }
    drop(n);
    let mut e = EstadoServico::carregar(Some(&c.dir.0));
    let pedir =
        |e: &mut EstadoServico, req| crate::laco::tratar_sem_driver(req, e, &c.dir.0, "sem NVIDIA");
    let Resposta::Estado(ipc) = pedir(&mut e, Requisicao::ObterEstado) else {
        panic!("esperava estado");
    };
    assert_eq!(ipc.motivo_pausa, Some(nvt_ipc::MotivoPausa::Desfazer));
    assert!(ipc.restauracao.unwrap().falha.unwrap().esgotada);
    let _ = pedir(&mut e, Requisicao::AplicarAgora);
    assert!(!e.autonomia_pausada);
    assert_eq!(e.restauracao_pendente_desde_unix, None);
}

// ── P18 ───────────────────────────────────────────────────────────────────

/// Logo após a falha do Desfazer, religar não pode parecer sucesso.
#[test]
fn p18_religar_logo_apos_falha_do_desfazer_nao_parece_sucesso() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.falhar_salvar(true);
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    let r = n.tratar(Requisicao::AplicarAgora, c.t + seg(1));
    assert!(matches!(r, Resposta::Erro { .. }), "{r:?}");
    assert!(n.servico().autonomia_pausada);
}

/// Restauração pendente por jogo: religar responde adiada pela restauração.
#[test]
fn p18_religar_com_jogo_aberto_diz_que_a_restauracao_vence() {
    let c = cena();
    drop(c.iniciado());
    let mut n = nucleo_com(
        &c.d,
        &c.dir,
        Portao::new(ProcessosFalsos::com_nomes(&["cs2.exe"])),
        c.t,
    );
    n.iniciar(c.t);
    let _ = n.tratar(Requisicao::RestaurarOriginal, c.t);
    let Resposta::Plano(p) = n.tratar(Requisicao::AplicarAgora, c.t) else {
        panic!("esperava plano adiado");
    };
    assert_eq!(
        p.adiada.map(|a| a.acao),
        Some(nvt_ipc::AcaoAdiada::RestaurarOriginal)
    );
    assert!(n.servico().autonomia_pausada);
}

// ── P23 ───────────────────────────────────────────────────────────────────

fn prefs(limite_fps: Option<u32>) -> Requisicao {
    Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::Desligado,
        qualidade: nvt_ipc::Qualidade::Equilibrado,
        limite_fps,
    }
}

/// Reset sem troca de versão: ciclo, reescaneamento e preferência não
/// regravam nem travam; só "Aplicar agora" religa.
#[test]
fn p23_reset_externo_pausa_e_so_aplicar_agora_religa() {
    for gatilho in ["ciclo", "reescanear", "preferencia"] {
        let c = cena();
        let mut n = c.iniciado();
        c.d.resetar_settings();
        c.d.mudar_pelo_usuario(&jogo_ref(), PRESET, 3);
        let antes = c.escritas();
        let t = c.t + seg(60);
        match gatilho {
            "ciclo" => n.ciclo(t, "teste"),
            "reescanear" => {
                let _ = n.tratar(Requisicao::ReescanearJogos, t);
            }
            _ => assert_eq!(n.tratar(prefs(Some(141)), t), Resposta::Ok),
        }
        assert_eq!(c.escritas(), antes, "{gatilho}");
        assert!(n.engine().estado().travadas.is_empty(), "{gatilho}");
        assert!(n.servico().autonomia_pausada, "{gatilho}");
        drop(n);

        // Reinício e preferência durante a pausa: nada gravado.
        let mut n = nucleo(&c.d, &c.dir, t);
        n.iniciar(t);
        assert_eq!(n.tratar(prefs(Some(120)), t), Resposta::Ok);
        assert_eq!(c.escritas(), antes, "{gatilho}");
        assert_eq!(n.engine().estado().preferencias.limite_fps, Some(120));
        assert_eq!(n.servico().geracao_restauracao, 0, "nada a restaurar");

        let r = n.tratar(Requisicao::AplicarAgora, t);
        assert!(matches!(r, Resposta::Plano(_)), "{r:?}");
        assert!(!n.servico().autonomia_pausada);
        assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
        assert_eq!(c.d.valor(&BASE, LIMITE), Some(120));
        assert_eq!(c.d.valor(&jogo_ref(), PRESET), Some(3), "escolha da pessoa");
    }
}

/// Troca de versão do driver continua reaplicando sozinha.
#[test]
fn p23_versao_nova_do_driver_reaplica_sozinha() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.mudar_versao(62210);
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "teste");
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
}

/// Desfazer durante a pausa do reset externo funciona e não mexe no que a
/// pessoa pôs.
#[test]
fn p23_desfazer_durante_a_pausa() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "teste");
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    c.d.mudar_pelo_usuario(&jogo_ref(), PRESET, 5); // valor do app, reposto
    let r = n.tratar(Requisicao::RestaurarOriginal, c.t + seg(61));
    assert!(
        matches!(r, Resposta::Restauracao { adiada: None, .. }),
        "{r:?}"
    );
    assert!(n.servico().autonomia_pausada);
    assert_eq!(
        n.servico().geracao_restauracao,
        1,
        "desfaz também o Windows"
    );
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_ON));
    assert_eq!(c.d.valor(&jogo_ref(), PRESET), None);
}

/// O motivo é persistido e vai no estado; o agente só vê a pausa, sem geração
/// nova de restauração.
#[test]
fn p23_motivo_persistido_e_no_estado() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "teste");
    drop(n);
    let mut n = nucleo(&c.d, &c.dir, c.t);
    let e = estado(&mut n, c.t);
    assert!(e.autonomia_pausada);
    assert_eq!(e.motivo_pausa, Some(nvt_ipc::MotivoPausa::ResetExterno));
    assert_eq!(e.restauracao, None);
    let r = n.tratar(Requisicao::AplicarAgora, c.t);
    assert!(matches!(r, Resposta::Plano(_)), "{r:?}");
    assert_eq!(estado(&mut n, c.t).motivo_pausa, None);
}

/// Com jogo aberto: a pausa não espera o jogo (nada é gravado), e o "Aplicar
/// agora" adiado continua autorizado quando ele fecha, mesmo após reiniciar.
#[test]
fn p23_aplicar_agora_adiado_pelo_jogo_reaplica_ao_fechar() {
    let c = cena();
    drop(c.iniciado());
    c.d.resetar_settings();
    let antes = c.escritas();
    let aberto = || Portao::new(ProcessosFalsos::com_nomes(&["cs2.exe"]));
    let mut n = nucleo_com(&c.d, &c.dir, aberto(), c.t);
    n.iniciar(c.t);
    assert!(n.servico().autonomia_pausada);
    assert!(n.pendente().is_none(), "nada a fazer quando o jogo fechar");
    let r = n.tratar(Requisicao::AplicarAgora, c.t);
    assert!(
        matches!(&r, Resposta::Plano(p) if p.adiada.is_some()),
        "{r:?}"
    );
    assert_eq!(c.escritas(), antes);
    drop(n);

    let mut n = nucleo(&c.d, &c.dir, c.t);
    n.iniciar(c.t);
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
    assert!(!n.servico().reaplicacao_autorizada, "vale uma vez");
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "outro reset");
    assert!(n.servico().autonomia_pausada);
}

/// `apply --yes` sem o serviço no ar também religa.
#[test]
fn p23_apply_pela_cli_reaplica() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "teste");
    drop(n);
    let mut n = nucleo(&c.d, &c.dir, c.t);
    crate::relatorio::gravar_local(&mut n, false, c.t).expect("apply");
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
}

/// "Aplicar melhorias recomendadas" não é o "Aplicar agora" explícito.
#[test]
fn p23_recomendadas_nao_reaplicam_o_reset() {
    let c = cena();
    let mut n = c.iniciado();
    c.d.resetar_settings();
    let antes = c.escritas();
    for _ in 0..2 {
        let r = n.aplicar_recomendadas(c.t + seg(60));
        assert!(matches!(r, Resposta::Erro { .. }), "{r:?}");
    }
    assert_eq!(c.escritas(), antes);
    assert!(n.servico().autonomia_pausada);
}

/// `servico.json` de antes destes campos lê sem erro: pausa = Desfazer.
#[test]
fn servico_json_antigo_le_sem_erro() {
    let dir = DirTemp::criado("servico-antigo");
    std::fs::write(
        dir.0.join("servico.json"),
        r#"{"autonomia_pausada":true,"pausada_em_unix":5,"ultima_aplicacao":null}"#,
    )
    .unwrap();
    let e = EstadoServico::carregar(Some(&dir.0));
    assert!(e.autonomia_pausada);
    assert_eq!(e.pausada_em_unix, Some(5));
    assert_eq!(e.motivo_da_pausa(), Some(nvt_ipc::MotivoPausa::Desfazer));
    assert_eq!(e.restauracao_ipc(), None);
}

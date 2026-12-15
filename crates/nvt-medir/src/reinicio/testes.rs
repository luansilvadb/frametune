use std::collections::BTreeSet;

use nvt_ambiente::Achado;

use super::*;
use crate::relatorio::gravar_fts;

mod sozinho;

/// Registro em memória (tudo no HKLM, em minúsculas). `quebrado`: valor que
/// recusa a gravação.
#[derive(Debug, Default, Clone)]
struct Registro {
    chaves: BTreeSet<String>,
    valores: BTreeMap<(String, String), u32>,
    quebrado: Option<&'static str>,
}

impl Sistema for Registro {
    fn ler_dword(&self, _: Raiz, chave: &str, valor: &str) -> Result<Option<u32>, String> {
        let k = (chave.to_lowercase(), valor.to_lowercase());
        Ok(self.valores.get(&k).copied())
    }
    fn ler_texto(&self, _: Raiz, _: &str, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn gravar_dword(&mut self, _: Raiz, chave: &str, valor: &str, d: u32) -> Result<(), String> {
        if self.quebrado == Some(valor) {
            return Err("acesso negado".into());
        }
        let chave = chave.to_lowercase();
        for (i, _) in chave.match_indices('\\') {
            self.chaves.insert(chave[..i].to_owned());
        }
        self.chaves.insert(chave.clone());
        self.valores.insert((chave, valor.to_lowercase()), d);
        Ok(())
    }
    fn gravar_texto(&mut self, _: Raiz, _: &str, _: &str, _: &str) -> Result<(), String> {
        unreachable!("a campanha só grava DWORD")
    }
    fn apagar_valor(&mut self, _: Raiz, chave: &str, valor: &str) -> Result<(), String> {
        self.valores
            .remove(&(chave.to_lowercase(), valor.to_lowercase()));
        Ok(())
    }
    fn chave_existe(&self, _: Raiz, chave: &str) -> bool {
        self.chaves.contains(&chave.to_lowercase())
    }
    fn apagar_chave_vazia(&mut self, _: Raiz, chave: &str) -> Result<(), String> {
        let chave = chave.to_lowercase();
        let filhas = format!("{chave}\\");
        if !self.valores.keys().any(|(c, _)| *c == chave)
            && !self.chaves.iter().any(|c| c.starts_with(&filhas))
        {
            self.chaves.remove(&chave);
        }
        Ok(())
    }
    fn hkcu_do_usuario(&self) -> bool {
        true
    }
}

/// Um PC em que o registro só vale depois de [`PcFalso::reiniciar`].
struct PcFalso {
    registro: Registro,
    /// O que já está no disco: é o que sobra de uma queda de energia.
    disco: Registro,
    /// Recusa descarregar o registro para o disco.
    disco_falha: bool,
    boot: IdBoot,
    /// Hora em que este boot começou, em segundos.
    ligou_s: u64,
    vale: Efetivo,
    /// VBS e HVCI presos ligados pelo firmware, sem sinal no registro.
    uefi: bool,
    maquina: Maquina,
    instalados: Levantamento,
    regras: Value,
    /// Frametime de um boot numa API, em 1/1024 ms.
    frametime: fn(&Efetivo, u32, &str) -> u32,
    esperas: Vec<Duration>,
    /// Interrompe a próxima medição no meio.
    cai: bool,
    /// O que só o `--sozinho` usa.
    so: sozinho::PcSo,
}

impl PcFalso {
    fn novo() -> Self {
        let mut registro = Registro::default();
        for (chave, valor, d) in [
            (DEVICE_GUARD, VBS, 1),
            (HVCI, "Enabled", 1),
            (MEMORIA, "FeatureSettings", 1),
            (VIDEO, "DpiMapIommuContiguous", 1),
        ] {
            registro.gravar_dword(Raiz::Hklm, chave, valor, d).unwrap();
        }
        let vale = Efetivo {
            vbs: true,
            hvci: true,
            credential_guard: false,
            spectre_v2: true,
            kva_shadow: false,
            hags: Some(true),
        };
        PcFalso {
            disco: registro.clone(),
            disco_falha: false,
            registro,
            boot: IdBoot {
                id: 7,
                ligado_ms: 3_600_000,
            },
            ligou_s: 1_800_000_000,
            vale,
            uefi: false,
            maquina: Maquina {
                windows: "26300.1".into(),
                gpu: "RTX 2060 SUPER".into(),
                driver: "621.40".into(),
                tela: "1920×1080 a 144 Hz".into(),
                commit: "abc1234".into(),
            },
            instalados: Levantamento::default(),
            regras: json!({"sha_settings": "s", "sha_base": "b"}),
            frametime: |_, _, _| 4096,
            esperas: Vec::new(),
            cai: false,
            so: sozinho::PcSo::default(),
        }
    }

    fn reiniciar(&mut self) {
        self.disco = self.registro.clone();
        self.ligar();
    }

    /// Queda de energia: some do registro o que não chegou ao disco.
    fn cair(&mut self) {
        self.registro = self.disco.clone();
        self.ligar();
    }

    fn ligar(&mut self) {
        let ler = |c: &str, v: &str| self.registro.ler_dword(Raiz::Hklm, c, v).unwrap();
        let desligado = ler(MEMORIA, "FeatureSettingsOverride") == Some(3)
            && ler(MEMORIA, "FeatureSettingsOverrideMask") == Some(3);
        self.vale = Efetivo {
            vbs: self.uefi || ler(DEVICE_GUARD, VBS) == Some(1),
            hvci: self.uefi || ler(HVCI, "Enabled") == Some(1),
            spectre_v2: !desligado,
            hags: Some(ler(VIDEO, "HwSchMode") != Some(1)),
            ..self.vale
        };
        // Fechar o Windows e ligar a placa-mãe.
        self.ligou_s += self.boot.ligado_ms / 1000 + 60;
        self.boot = IdBoot {
            id: self.boot.id + 1,
            ligado_ms: 60_000,
        };
    }

    fn instalar(&mut self, anticheat: &str) {
        self.instalados.achados.push(Achado {
            anticheat: anticheat.into(),
            onde: "jogo".into(),
        });
    }
}

impl Pc for PcFalso {
    type S = Registro;
    fn sistema(&self) -> &Registro {
        &self.registro
    }
    fn sistema_mut(&mut self) -> &mut Registro {
        &mut self.registro
    }
    fn descarregar(&mut self) -> Result<(), String> {
        if self.disco_falha {
            return Err("disco recusou".into());
        }
        self.disco = self.registro.clone();
        Ok(())
    }
    fn boot(&self) -> Result<IdBoot, String> {
        Ok(self.boot)
    }
    fn efetivo(&self) -> Result<Efetivo, String> {
        Ok(self.vale)
    }
    fn maquina(&self) -> Result<Maquina, String> {
        Ok(self.maquina.clone())
    }
    fn regras(&self) -> Result<Value, String> {
        Ok(self.regras.clone())
    }
    fn levantar(&self) -> Levantamento {
        self.instalados.clone()
    }
    fn esperar(&mut self, d: Duration) -> Result<(), String> {
        self.esperas.push(d);
        self.boot.ligado_ms += d.as_millis() as u64;
        Ok(())
    }
    fn medir_boot(&mut self, pasta: &Path, _: u64) -> Result<(), String> {
        for s in Simulador::TODOS {
            let meta = json!({"cena": s.cena(), "gpu": self.maquina.gpu, "regras": self.regras});
            gravar_json(&pasta.join(s.nome()).join("meta.json"), &meta)?;
        }
        for api in apis() {
            let k = (self.frametime)(&self.vale, self.boot.id, api.nome);
            let dir = pasta.join(api.sim.nome()).join("livre").join(api.nome);
            gravar_fts(&dir, BASE, k, SESSOES_BOOT);
            if std::mem::take(&mut self.cai) {
                return Err("queda".into());
            }
            assert!(!std::mem::take(&mut self.so.morre), "queda de energia");
        }
        Ok(())
    }
}

/// Um PC e a pasta das campanhas dele, apagada no fim.
struct Bancada {
    pc: PcFalso,
    raiz: PathBuf,
    semente: u64,
    /// Registro e estado de antes de tudo.
    antes: (Registro, Efetivo),
}

impl Drop for Bancada {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.raiz);
    }
}

impl Bancada {
    fn nova(nome: &str) -> Self {
        let raiz =
            std::env::temp_dir().join(format!("nvt-medir-reinicio-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let pc = PcFalso::novo();
        let antes = (pc.registro.clone(), pc.vale);
        Bancada {
            pc,
            raiz,
            semente: 42,
            antes,
        }
    }

    fn iniciar(&mut self, candidatos: &[&str]) -> Result<Andamento, String> {
        let c: Vec<String> = candidatos.iter().map(|c| (*c).to_owned()).collect();
        let alvo = Alvo::descobrir(c);
        iniciar_com(&mut self.pc, &self.raiz, "c1".into(), &alvo, self.semente)
    }

    fn continuar(&mut self) -> Result<Andamento, String> {
        continuar_com(&mut self.pc, &self.raiz)
    }

    fn campanha(&self) -> Campanha {
        ler(&self.raiz).unwrap().expect("sem campanha")
    }

    /// Reinicia e continua até a campanha acabar; devolve o relatório.
    fn ate_o_fim(&mut self) -> String {
        for _ in 0..50 {
            self.pc.reiniciar();
            if self.continuar().unwrap() == Andamento::Voltou(None) {
                return std::fs::read_to_string(self.raiz.join("c1/relatorio.txt")).unwrap();
            }
        }
        panic!("a campanha não acabou");
    }

    /// Reinicia e continua até um boot que sirva, ainda sem medir.
    fn ate(&mut self, serve: impl Fn(&Campanha) -> bool) {
        for _ in 0..50 {
            self.pc.reiniciar();
            if serve(&self.campanha()) {
                return;
            }
            assert_eq!(self.continuar().unwrap(), Andamento::Reiniciar);
        }
        panic!("nenhum boot serviu");
    }

    /// `nvt-medir voltar`, com o reinício que ele pedir: tudo como antes?
    /// E continua assim se a energia cair logo depois?
    fn voltar_e_conferir(&mut self) {
        let mut a = voltar_com(&mut self.pc, &self.raiz).unwrap();
        // O registro volta já na primeira vez; o reinício só faz valer.
        self.registro_igual();
        if a == Some(Andamento::Reiniciar) {
            // Sem reiniciar, continua pedindo.
            assert_eq!(voltar_com(&mut self.pc, &self.raiz).unwrap(), a);
            self.pc.reiniciar();
            a = voltar_com(&mut self.pc, &self.raiz).unwrap();
        }
        assert_eq!(a, Some(Andamento::Voltou(None)));
        self.tudo_igual();
        self.pc.cair();
        self.tudo_igual();
    }

    fn registro_igual(&self) {
        assert_eq!(self.pc.registro.valores, self.antes.0.valores);
        assert_eq!(self.pc.registro.chaves, self.antes.0.chaves);
    }

    fn tudo_igual(&self) {
        self.registro_igual();
        assert_eq!(self.pc.vale, self.antes.1);
        assert!(ler(&self.raiz).unwrap().is_none());
    }
}

/// 3 % mais rápido sem HAGS; o resto não muda nada.
fn sem_hags_ganha(e: &Efetivo, boot: u32, _: &str) -> u32 {
    let k = if e.hags == Some(false) { 3973 } else { 4096 };
    k + boot * 7 % 5
}

#[test]
fn campanha_atravessa_os_reinicios_e_so_promove_o_ganho_confirmado() {
    let mut b = Bancada::nova("inteira");
    b.pc.frametime = sem_hags_ganha;
    let a = b.iniciar(&["hags-1", "mitigacoes-cpu-0"]).unwrap();
    assert_eq!(a, Andamento::Reiniciar);
    // O boot em que o lado foi gravado nunca é medido.
    assert!(b.continuar().unwrap_err().contains("este ainda é o boot"));
    assert_eq!(b.campanha().feitos, 0);
    // Uma segunda campanha não passa por cima.
    assert!(b.iniciar(&["hags-1"]).unwrap_err().contains("já há uma"));

    let r = b.ate_o_fim();
    assert!(r.contains("\nhags-1: PROMOVER"), "{r}");
    assert!(r.contains("\nmitigacoes-cpu-0: fora: sem ganho"), "{r}");
    b.tudo_igual();
    // 4 blocos de 3 lados na descoberta, e 4 de 2 na confirmação: só quem
    // ganhou volta a ser medido, em boots novos.
    let c: Campanha = ler_json(&b.raiz.join("c1/campanha.json")).unwrap().unwrap();
    assert_eq!((c.feitos, c.agenda.len()), (20, 20));
    assert!(
        c.agenda[12..]
            .iter()
            .all(|p| p.fase == Fase::Confirmacao && p.lado != "mitigacoes-cpu-0")
    );
    // Toda medição começa com o PC ligado há 3 min.
    assert_eq!(b.pc.esperas, vec![Duration::from_secs(120); 20]);
}

#[test]
fn a_ordem_sorteada_se_inverte_a_cada_bloco() {
    let c = ["hags-1".to_owned(), "mitigacoes-cpu-0".to_owned()];
    for semente in 1..20 {
        let a = agenda(&c, Fase::Descoberta, semente).unwrap();
        let blocos: Vec<Vec<&str>> = a
            .chunks(3)
            .map(|b| b.iter().map(|p| p.lado.as_str()).collect())
            .collect();
        assert_eq!(blocos.len(), BLOCOS as usize);
        for par in blocos.chunks(2) {
            let mut volta = par[1].clone();
            volta.reverse();
            assert_eq!(par[0], volta);
            volta.sort_unstable();
            assert_eq!(volta, ["base", "hags-1", "mitigacoes-cpu-0"]);
        }
    }
}

#[test]
fn diferenca_entre_boots_nao_vira_ganho() {
    // Um PC que muda sozinho, com o candidato sem efeito nenhum: 1 % mais
    // rápido a cada boot, ou boots bons e ruins com até 6 % de distância.
    let tendencia: fn(&Efetivo, u32, &str) -> u32 = |_, n, _| 4096 - n * 41;
    let sorte: fn(&Efetivo, u32, &str) -> u32 =
        |_, n, _| 4096 + (n.wrapping_mul(0x9E37_79B1) >> 16) % 7 * 41;
    for semente in 1..=8 {
        for frametime in [tendencia, sorte] {
            let mut b = Bancada::nova("ruido");
            b.semente = semente;
            b.pc.frametime = frametime;
            b.iniciar(&["hags-1"]).unwrap();
            let r = b.ate_o_fim();
            assert!(r.contains("\nhags-1: fora"), "{r}");
        }
    }
}

/// Sem HAGS, o DX11 fica 4 % mais lento e o Vulkan 3 % mais rápido.
fn hags_ganha_no_dx11(e: &Efetivo, boot: u32, api: &str) -> u32 {
    let k = match (api, e.hags) {
        ("dx11", Some(false)) => 4260,
        ("vulkan", Some(false)) => 3973,
        _ => 4096,
    };
    k + boot * 7 % 5
}

#[test]
fn so_confirma_a_mesma_medicao() {
    type Estraga = fn(&mut Bancada);
    let casos: [(&str, Estraga); 8] = [
        ("Windows 26300.1 → 2", |b| {
            b.pc.maquina.windows = "2".into()
        }),
        ("GPU RTX 2060 SUPER → 2", |b| {
            b.pc.maquina.gpu = "2".into()
        }),
        ("driver 621.40 → 2", |b| b.pc.maquina.driver = "2".into()),
        ("tela 1920×1080 a 144 Hz → 2", |b| {
            b.pc.maquina.tela = "2".into();
        }),
        ("estado do Windows", |b| b.pc.vale.hvci = false),
        ("cena do nvt-sim ou regras do app", |b| {
            b.pc.regras["sha_base"] = "outra".into();
        }),
        ("cena do nvt-bevy ou regras do app", |b| {
            let meta = b.raiz.join("c1/boot-03/nvt-bevy/meta.json");
            let mut m: Value = ler_json(&meta).unwrap().unwrap();
            m["cena"] = "outra".into();
            gravar_json(&meta, &m).unwrap();
        }),
        ("cena do nvt-sim ou regras do app", |b| {
            std::fs::remove_file(b.raiz.join("c1/boot-08/nvt-sim/meta.json")).unwrap();
        }),
    ];
    let confirmar = |b: &mut Bancada, id: &str| {
        let alvo = Alvo::confirmar(&b.raiz, id)?;
        iniciar_com(&mut b.pc, &b.raiz, "c2".into(), &alvo, 7)
    };
    let nada = |b: &Bancada| {
        b.registro_igual();
        assert!(ler(&b.raiz).unwrap().is_none());
        assert!(!b.raiz.join("c2").exists());
    };
    for (motivo, estraga) in casos {
        let mut b = Bancada::nova("outra-medicao");
        b.pc.frametime = hags_ganha_no_dx11;
        b.iniciar(&["hags-1"]).unwrap();
        b.ate_o_fim();
        estraga(&mut b);
        let e = confirmar(&mut b, "c1").unwrap_err();
        assert!(e.contains("porque mudou") && e.contains(motivo), "{e}");
        nada(&b);
    }

    // Não é uma descoberta inteira: não existe, parou no meio ou já foi
    // confirmada pelo kit.
    let mut b = Bancada::nova("sem-descoberta");
    assert!(confirmar(&mut b, "c1").unwrap_err().contains("não há essa"));
    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    b.continuar().unwrap();
    b.voltar_e_conferir();
    assert!(confirmar(&mut b, "c1").unwrap_err().contains("até o fim"));
    let mut b = Bancada::nova("ja-confirmada");
    b.pc.frametime = sem_hags_ganha;
    b.iniciar(&["hags-1"]).unwrap();
    b.ate_o_fim();
    assert!(confirmar(&mut b, "c1").unwrap_err().contains("até o fim"));
    // Quem ganhou foi o candidato; o original só foi 1,5 % melhor numa API.
    let mut b = Bancada::nova("nada-a-confirmar");
    b.pc.frametime = |e, _, api| match (api, e.hags) {
        ("dx11", Some(false)) => 4157,
        ("vulkan", Some(false)) => 3973,
        _ => 4096,
    };
    b.iniciar(&["hags-1"]).unwrap();
    b.ate_o_fim();
    let e = confirmar(&mut b, "c1").unwrap_err();
    assert!(e.contains("não há o que confirmar"), "{e}");
    nada(&b);
}

#[test]
fn a_melhora_confirma_no_grupo_em_que_apareceu() {
    /// (Oscilação, frametime p99, CPU→tela) de um lado.
    type Lado = (f64, f64, f64);
    let api = &apis()[0];
    let sentido = ("hags-1", BASE);
    // Na descoberta, o original só passou de 2 % na latência.
    let descoberta: [Lado; 2] = [(1.0, 4.07, 10.4), (1.0, 4.0, 10.0)];
    let casos: [([Lado; 2], &str, Efeito); 4] = [
        // Agora também na estabilidade, que vem antes e não pode esconder a
        // latência.
        (
            [(1.0, 4.1, 10.4), (1.0, 4.0, 10.0)],
            "CONFIRMOU: melhora (latência), de novo em CPU→tela média -3.85%",
            Efeito::Melhora(Grupo::Latencia),
        ),
        (
            [(1.0, 4.1, 10.0), (1.0, 4.0, 10.0)],
            "NÃO CONFIRMOU: melhora (latência) só na descoberta (na confirmação: melhora (estabilidade))",
            Efeito::Neutro,
        ),
        // Repetiu, mas abaixo dos 2 %.
        (
            [(1.0, 4.0, 10.19), (1.0, 4.0, 10.0)],
            "NÃO CONFIRMOU: melhora (latência) só na descoberta (na confirmação: sem efeito)",
            Efeito::Neutro,
        ),
        // Repetiu, com uma piora que a descoberta não tinha.
        (
            [(1.0, 4.0, 10.4), (1.05, 4.0, 10.0)],
            "piora (estabilidade) na confirmação (na descoberta: melhora (latência))",
            Efeito::Piora(Grupo::Estabilidade),
        ),
    ];
    for (confirmacao, texto, efeito) in casos {
        let mut m = BTreeMap::new();
        for (fase, lados) in [
            (Fase::Descoberta, descoberta),
            (Fase::Confirmacao, confirmacao),
        ] {
            for (lado, (oscilacao, ft, tela)) in ["hags-1", BASE].into_iter().zip(lados) {
                let boots = (0..4).map(|i| {
                    let k = 1.0 + f64::from(i) / 1e4;
                    Sessao {
                        rotulo: lado.into(),
                        frames: 1,
                        oscilacao: oscilacao * k,
                        fps_medio: 250.0,
                        low_1: 200.0,
                        ft_p99: ft * k,
                        tela_media: Some(tela * k),
                        tela_p99: None,
                        entrada_tela_media: None,
                        entrada_tela_p99: None,
                        entrada_media: None,
                        entrada_p99: None,
                        inicio_ms: None,
                        modo: String::new(),
                    }
                });
                m.insert((fase, lado.to_owned(), api.nome), boots.collect());
            }
        }
        let r = confirmou(&Medidos(m), sentido, api);
        assert_eq!(r, (texto.to_owned(), efeito));
    }
}

/// A linha “sem piora” de um candidato no relatório.
fn linha_sem_piora(relatorio: &str) -> &str {
    let mut linhas = relatorio
        .lines()
        .filter(|l| l.trim_start().starts_with("sem piora:"));
    let linha = linhas.next().expect("sem a linha de sem piora");
    assert!(linhas.next().is_none(), "mais de uma linha: {relatorio}");
    linha
}

#[test]
fn relatorio_diz_se_houve_piora_sem_mudar_a_decisao() {
    // Ganho confirmado e candidato sem efeito: nenhum dos dois piorou.
    let mut b = Bancada::nova("sem-piora-sim");
    b.pc.frametime = sem_hags_ganha;
    b.iniciar(&["hags-1", "mitigacoes-cpu-0"]).unwrap();
    let r = b.ate_o_fim();
    let promover =
        "\nhags-1: PROMOVER: melhora confirmada e não piora em nenhuma API\n sem piora: sim\n";
    assert!(r.contains(promover), "{r}");
    let fora = "\nmitigacoes-cpu-0: fora: sem ganho medido\n sem piora: sim\n";
    assert!(r.contains(fora), "{r}");
    // Guardado na campanha arquivada, e a leitura de uma campanha de antes
    // dele segue valendo.
    let c: Campanha = ler_json(&b.raiz.join("c1/campanha.json")).unwrap().unwrap();
    let esperado = [
        ("hags-1", SemPiora::Sim),
        ("mitigacoes-cpu-0", SemPiora::Sim),
    ];
    assert_eq!(c.sem_piora, esperado.map(|(n, v)| (n.to_owned(), v)).into());
    let mut velha = serde_json::to_value(&c).unwrap();
    velha.as_object_mut().unwrap().remove("sem_piora").unwrap();
    let velha: Campanha = serde_json::from_value(velha).unwrap();
    assert!(velha.sem_piora.is_empty());

    // O DX11 piora 4 % e o Vulkan melhora: a decisão segue CONSULTAR, e a
    // linha diz a métrica e a API que pioraram, só elas.
    let mut b = Bancada::nova("sem-piora-nao");
    b.pc.frametime = hags_ganha_no_dx11;
    b.iniciar(&["hags-1"]).unwrap();
    let r = b.ate_o_fim();
    assert!(r.contains("\nhags-1: CONSULTAR"), "{r}");
    let linha = linha_sem_piora(&r);
    assert!(
        linha.starts_with(" sem piora: não (dx11: frametime p99 +"),
        "{linha}"
    );
    assert!(
        linha.contains(", 1% low -3.") && linha.ends_with(')'),
        "{linha}"
    );
    assert!(
        !linha.contains("dx12") && !linha.contains("vulkan"),
        "{linha}"
    );
    let c: Campanha = ler_json(&b.raiz.join("c1/campanha.json")).unwrap().unwrap();
    assert!(matches!(&c.sem_piora["hags-1"], SemPiora::Nao(v) if v.len() == 1));
}

#[test]
fn sem_piora_nos_boots_medidos() {
    let api = &apis()[0];
    // `n` boots de um lado, com a oscilação de `osc` (o resto não muda).
    let boots = |lado: &str, osc: f64, n: u32| -> Vec<Sessao> {
        (0..n)
            .map(|i| Sessao {
                rotulo: lado.into(),
                frames: 1,
                oscilacao: osc * (1.0 + f64::from(i) / 1e4),
                fps_medio: 250.0,
                low_1: 200.0,
                ft_p99: 4.0,
                tela_media: Some(10.0),
                tela_p99: None,
                entrada_tela_media: None,
                entrada_tela_p99: None,
                entrada_media: None,
                entrada_p99: None,
                inicio_ms: None,
                modo: String::new(),
            })
            .collect()
    };
    let cand = "hags-1";
    let medidos = |lados: &[(Fase, &str, &str, f64, u32)]| {
        let mut m = BTreeMap::new();
        for (fase, lado, api, osc, n) in lados {
            let nome = apis().into_iter().find(|a| a.nome == *api).unwrap().nome;
            m.insert((*fase, (*lado).to_owned(), nome), boots(lado, *osc, *n));
        }
        Medidos(m)
    };
    // Todas as APIs, só a descoberta, sem diferença: sem piora, e sem pedir
    // confirmação.
    let todas = |osc_cand: f64, n_dx11: u32| {
        let mut v = Vec::new();
        for a in apis() {
            let n = if a.nome == "dx11" { n_dx11 } else { 4 };
            v.push((Fase::Descoberta, BASE, a.nome, 10.0, 4));
            v.push((Fase::Descoberta, cand, a.nome, osc_cand, n));
        }
        v
    };
    assert_eq!(sem_piora(&medidos(&todas(10.0, 4)), cand), SemPiora::Sim);
    // Boots a menos que o mínimo, ou um candidato que nem foi medido numa API.
    let mut curto = todas(10.0, 3);
    curto.retain(|(f, l, a, ..)| !(*f == Fase::Descoberta && *l == cand && *a == "vulkan"));
    let v = sem_piora(&medidos(&curto), cand);
    assert_eq!(
        v.linha(),
        "sem piora: indeterminado (dx11: boots insuficientes (4 de cada lado, no mínimo); \
         vulkan: boots insuficientes (4 de cada lado, no mínimo))"
    );
    // Piora na descoberta vale mais que o que faltou.
    let v = sem_piora(&medidos(&todas(13.0, 3)), cand);
    let SemPiora::Nao(pioras) = &v else {
        panic!("{v:?}");
    };
    assert_eq!(pioras.len(), 2, "{v:?}");
    assert_eq!(pioras[0], "dx12: oscilação +30.00%");
    assert_eq!(pioras[1], "vulkan: oscilação +30.00%");
    // A piora que só os boots da confirmação mostraram também conta, e a
    // linha diz a fase.
    let mut so_na_confirmacao = todas(10.0, 4);
    so_na_confirmacao.push((Fase::Confirmacao, BASE, api.nome, 10.0, 4));
    so_na_confirmacao.push((Fase::Confirmacao, cand, api.nome, 13.0, 4));
    let v = sem_piora(&medidos(&so_na_confirmacao), cand);
    assert_eq!(
        v,
        SemPiora::Nao(vec![format!(
            "{}: oscilação +30.00% na confirmação",
            api.nome
        )])
    );
    // Confirmação sem piora, mesmo com melhora na descoberta: continua "sim".
    let mut confirmada = todas(7.0, 4);
    confirmada.push((Fase::Confirmacao, BASE, api.nome, 10.0, 4));
    confirmada.push((Fase::Confirmacao, cand, api.nome, 7.0, 4));
    assert_eq!(sem_piora(&medidos(&confirmada), cand), SemPiora::Sim);
}

#[test]
fn voltar_em_qualquer_ponto_devolve_o_original() {
    let candidatos = ["vbs-0", "hvci-0", "mitigacoes-cpu-0", "hags-1"];
    for medidos in 0..=8 {
        for reiniciado in [false, true] {
            let mut b = Bancada::nova(&format!("voltar-{medidos}-{reiniciado}"));
            b.iniciar(&candidatos).unwrap();
            for _ in 0..medidos {
                b.pc.reiniciar();
                assert_eq!(b.continuar().unwrap(), Andamento::Reiniciar);
            }
            if reiniciado {
                b.pc.reiniciar();
            }
            b.voltar_e_conferir();
        }
    }
}

#[test]
fn medicao_interrompida_recomeca_no_mesmo_passo_ou_volta() {
    let mut b = Bancada::nova("queda");
    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    b.pc.cai = true;
    b.continuar().unwrap_err();
    assert_eq!(b.campanha().feitos, 0);
    // O PC caiu junto: o passo é medido inteiro num boot novo, e o que ficou
    // pela metade não entra.
    b.pc.reiniciar();
    assert_eq!(b.continuar().unwrap(), Andamento::Reiniciar);
    assert_eq!(b.campanha().feitos, 1);
    assert!(b.raiz.join("c1/boot-01.descartado-1").is_dir());
    // Interrompido depois de medir e antes de contar: não mede outra vez.
    let mut c = b.campanha();
    c.feitos = 0;
    c.etapa = Etapa::Gravado(b.pc.boot);
    c.gravar(&b.raiz).unwrap();
    let medicoes = b.pc.esperas.len();
    assert_eq!(b.continuar().unwrap(), Andamento::Reiniciar);
    assert_eq!((b.campanha().feitos, b.pc.esperas.len()), (1, medicoes));
    b.voltar_e_conferir();
}

#[test]
fn gravacao_pela_metade_ainda_volta() {
    let mut no_iniciar = 0;
    for semente in 1..=6 {
        let mut b = Bancada::nova("metade");
        b.semente = semente;
        b.pc.registro.quebrado = Some("FeatureSettingsOverrideMask");
        let mut r = b.iniciar(&["mitigacoes-cpu-0"]);
        no_iniciar += u32::from(r.is_err());
        while r.is_ok() {
            b.pc.reiniciar();
            r = b.continuar();
        }
        // Sempre com a saída, também no primeiro comando.
        let e = r.unwrap_err();
        assert!(e.contains("acesso negado"), "{e}");
        assert!(e.contains("não está como antes"), "{e}");
        assert!(e.contains("`nvt-medir voltar`"), "{e}");
        // O original do que chegou a ser gravado já estava no disco.
        assert_eq!(b.campanha().etapa, Etapa::AGravar);
        assert!(!b.campanha().originais.is_empty());
        assert_ne!(b.pc.registro.valores, b.antes.0.valores);
        b.voltar_e_conferir();
    }
    assert!((1..6).contains(&no_iniciar), "{no_iniciar}");
}

#[test]
fn queda_que_desfaz_a_volta_nao_passa_por_original() {
    let sem_vbs = |c: &Campanha| c.passo().unwrap().lado == "vbs-0";
    // A energia cai com a volta conferida e ainda fora do disco...
    let mut b = Bancada::nova("disco-volta");
    b.iniciar(&["vbs-0"]).unwrap();
    b.ate(sem_vbs);
    b.pc.disco_falha = true;
    voltar_com(&mut b.pc, &b.raiz).unwrap_err();
    b.registro_igual();
    assert!(b.campanha().originais.is_empty());
    b.pc.disco_falha = false;
    b.pc.cair();
    assert!(!b.pc.vale.vbs);
    b.voltar_e_conferir();

    // ... ou com ela já dada por feita, à espera do reinício.
    let mut b = Bancada::nova("disco-espera");
    b.iniciar(&["vbs-0"]).unwrap();
    b.ate(sem_vbs);
    let velho = b.pc.disco.clone();
    let a = voltar_com(&mut b.pc, &b.raiz).unwrap();
    assert_eq!(a, Some(Andamento::Reiniciar));
    b.pc.disco = velho;
    b.pc.cair();
    assert!(!b.pc.vale.vbs);
    b.voltar_e_conferir();

    // A base depois de um candidato também é uma volta.
    let mut b = Bancada::nova("disco-base");
    b.iniciar(&["vbs-0"]).unwrap();
    b.ate(|c| sem_vbs(c) && c.agenda.get(c.feitos + 1).is_some_and(|p| p.lado == BASE));
    b.pc.disco_falha = true;
    let e = b.continuar().unwrap_err();
    assert!(e.contains("disco recusou"), "{e}");
    assert!(b.campanha().originais.is_empty());
    b.pc.disco_falha = false;
    b.pc.cair();
    assert!(!b.pc.vale.vbs);
    assert_eq!(b.continuar().unwrap(), Andamento::Reiniciar);
    b.registro_igual();
    b.ate_o_fim();
    b.tudo_igual();
}

#[test]
fn ajuste_que_nao_pegou_para_a_campanha() {
    let mut b = Bancada::nova("uefi");
    b.pc.uefi = true;
    b.iniciar(&["vbs-0"]).unwrap();
    let erro = loop {
        b.pc.reiniciar();
        if let Err(e) = b.continuar() {
            break e;
        }
    };
    assert!(erro.contains("não pegou"), "{erro}");
    let c = b.campanha();
    assert_eq!(c.passo().unwrap().lado, "vbs-0");
    assert!(!c.pasta_boot(&b.raiz, c.feitos).exists());
    b.voltar_e_conferir();
}

#[test]
fn trava_de_anticheat_no_comeco_e_no_meio() {
    let mut b = Bancada::nova("trava");
    b.pc.instalar("Riot Vanguard");
    for c in ["vbs-0", "hvci-0"] {
        let e = b.iniciar(&["hags-1", c]).unwrap_err();
        assert!(e.contains("Riot Vanguard"), "{e}");
        b.tudo_igual();
    }
    // Sem desligar proteção, o anticheat não impede.
    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    b.continuar().unwrap();
    b.voltar_e_conferir();

    // Um jogo instalado no meio trava a campanha, mas nunca a volta.
    let mut b = Bancada::nova("trava-no-meio");
    b.iniciar(&["vbs-0"]).unwrap();
    b.ate(|c| c.passo().unwrap().lado == "vbs-0");
    let feitos = b.campanha().feitos;
    b.pc.instalar("Riot Vanguard");
    let e = b.continuar().unwrap_err();
    assert!(e.contains("Riot Vanguard"), "{e}");
    // Quem joga precisa saber que a proteção não voltou sozinha.
    assert!(
        e.contains("segue desligada neste PC (VBS, integridade de memória (HVCI))"),
        "{e}"
    );
    assert!(e.contains("`nvt-medir voltar`"), "{e}");
    assert_eq!(b.campanha().feitos, feitos);
    // Nem grava o lado seguinte, com a medição já contada.
    let (mut c, registro) = (b.campanha(), b.pc.registro.valores.clone());
    c.etapa = Etapa::AGravar;
    c.gravar(&b.raiz).unwrap();
    assert!(b.continuar().unwrap_err().contains("Riot Vanguard"));
    assert_eq!(b.pc.registro.valores, registro);
    b.voltar_e_conferir();
}

fn nomes(lados: &[&str]) -> Vec<String> {
    lados.iter().map(|c| (*c).to_owned()).collect()
}

#[test]
fn anticheat_sem_exigencia_na_tabela_avisa_e_deixa_medir() {
    // Fonte que não diz (Easy Anti-Cheat), entrada sem fonte (BattlEye) e
    // anticheat fora da tabela: nenhum bloqueia, todos avisam.
    for anticheat in ["Easy Anti-Cheat", "BattlEye", "Anticheat fora da tabela"] {
        for c in ["vbs-0", "hvci-0", "mitigacoes-cpu-0"] {
            let mut b = Bancada::nova("aviso-sem-exigencia");
            b.pc.instalar(anticheat);
            assert_eq!(b.iniciar(&[c]).unwrap(), Andamento::Reiniciar, "{c}");
            let a = avisos_da_trava(&b.pc.instalados, &nomes(&[c])).unwrap();
            assert_eq!(a.len(), 1, "{anticheat}: {c}: {a:?}");
            assert!(
                a[0].starts_with(&format!("{c}: {anticheat} (jogo): ")),
                "{a:?}"
            );
            b.voltar_e_conferir();
        }
    }
    // Um anticheat que aparece no meio, sem exigência, não para a campanha.
    let mut b = Bancada::nova("aviso-no-meio");
    b.iniciar(&["vbs-0"]).unwrap();
    b.ate(|c| c.passo().unwrap().lado == "vbs-0");
    b.pc.instalar("Easy Anti-Cheat");
    assert_eq!(b.continuar().unwrap(), Andamento::Reiniciar);
    b.voltar_e_conferir();
    // Os avisos seguem a ordem do pedido, um por candidato.
    let mut b = Bancada::nova("aviso-ordem");
    b.pc.instalar("Easy Anti-Cheat");
    let a = avisos_da_trava(&b.pc.instalados, &nomes(&["hvci-0", "hags-1", "vbs-0"])).unwrap();
    let a: Vec<&str> = a.iter().map(|l| l.split(':').next().unwrap()).collect();
    assert_eq!(a, ["hvci-0", "vbs-0"]);
    assert!(avisos_da_trava(&b.pc.instalados, &nomes(&["tudo-errado"])).is_err());
}

#[test]
fn faceit_bloqueia_vbs_0_e_deixa_hvci_0_com_aviso() {
    let mut b = Bancada::nova("faceit");
    b.pc.instalar("FACEIT");
    let e = b.iniciar(&["vbs-0"]).unwrap_err();
    assert!(e.contains("vbs-0: FACEIT (jogo) exige VBS"), "{e}");
    b.tudo_igual();
    // O hvci-0 mantém a VBS: passa, com o aviso do que o FACEIT não exige.
    assert_eq!(b.iniciar(&["hvci-0"]).unwrap(), Andamento::Reiniciar);
    let a = avisos_da_trava(&b.pc.instalados, &nomes(&["hvci-0"])).unwrap();
    assert_eq!(a.len(), 1, "{a:?}");
    assert!(a[0].starts_with("hvci-0: FACEIT (jogo): não há exigência de integridade"));
    b.voltar_e_conferir();
    // Junto de outro candidato que passa, o que o FACEIT exige ainda recusa.
    let e = b.iniciar(&["hvci-0", "vbs-0"]).unwrap_err();
    assert!(e.contains("vbs-0: FACEIT (jogo) exige VBS"), "{e}");
    assert!(!e.contains("hvci-0:"), "{e}");
    b.tudo_igual();
}

#[test]
fn vanguard_bloqueia_a_vbs_e_a_hvci_e_deixa_a_cpu_com_aviso() {
    let mut b = Bancada::nova("vanguard");
    b.pc.instalar("Riot Vanguard");
    for c in ["vbs-0", "hvci-0"] {
        let e = b.iniciar(&[c]).unwrap_err();
        assert!(
            e.contains(&format!("{c}: Riot Vanguard (jogo) exige ")),
            "{e}"
        );
        b.tudo_igual();
    }
    assert_eq!(
        b.iniciar(&["mitigacoes-cpu-0"]).unwrap(),
        Andamento::Reiniciar
    );
    let a = avisos_da_trava(&b.pc.instalados, &nomes(&["mitigacoes-cpu-0"])).unwrap();
    assert_eq!(a.len(), 1, "{a:?}");
    b.voltar_e_conferir();
}

#[test]
fn falha_da_varredura_bloqueia_todo_candidato_que_desliga_protecao() {
    let mut b = Bancada::nova("varredura-falha");
    b.pc.instalados.falhas.push("Steam: negado".into());
    for c in ["vbs-0", "hvci-0", "mitigacoes-cpu-0"] {
        let e = b.iniciar(&[c]).unwrap_err();
        assert!(
            e.contains(&format!(
                "{c}: não deu para conferir os jogos instalados: Steam: negado"
            )),
            "{e}"
        );
        b.tudo_igual();
    }
    // Quem não desliga proteção não depende da varredura.
    assert_eq!(b.iniciar(&["hags-1"]).unwrap(), Andamento::Reiniciar);
    b.voltar_e_conferir();
    // E sem anticheat nem falha, nada a bloquear nem a avisar.
    let limpo = Levantamento::default();
    let todos = nomes(&["vbs-0", "hvci-0", "mitigacoes-cpu-0", "hags-1", "hags-2"]);
    assert!(avisos_da_trava(&limpo, &todos).unwrap().is_empty());
    let b = Bancada::nova("varredura-limpa");
    assert!(b.pc.instalados.falhas.is_empty() && b.pc.instalados.achados.is_empty());
}

#[test]
fn so_mede_boots_comparaveis() {
    let mut b = Bancada::nova("comparaveis");
    // Com código fora do commit, nem começa.
    b.pc.maquina.commit = format!("abc1234{}", auto::MUDANCAS);
    b.iniciar(&["hags-1"]).unwrap_err();
    b.tudo_igual();
    b.pc.maquina.commit = "abc1234".into();

    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    b.pc.boot.ligado_ms = (LIMITE_S + 1) * 1000;
    assert!(b.continuar().unwrap_err().contains("reinicie de novo"));
    b.pc.reiniciar();
    b.pc.maquina.driver = "999.99".into();
    let e = b.continuar().unwrap_err();
    assert!(e.contains("driver 621.40 → 999.99"), "{e}");
    b.pc.maquina.driver = "621.40".into();
    // Registro mexido por outro programa.
    let lado = b.campanha().passo().unwrap().lado.clone();
    let outro = if lado == BASE { 1 } else { 2 };
    b.pc.registro
        .gravar_dword(Raiz::Hklm, VIDEO, "HwSchMode", outro)
        .unwrap();
    assert!(b.continuar().unwrap_err().contains("mudou fora do kit"));
    assert_eq!((b.campanha().feitos, b.pc.esperas.len()), (0, 0));
}

#[test]
fn voltar_avisa_quando_o_original_nao_volta_a_valer() {
    let mut b = Bancada::nova("aviso");
    b.iniciar(&["hags-1"]).unwrap();
    b.pc.reiniciar();
    b.continuar().unwrap();
    b.pc.reiniciar();
    b.pc.vale.hags = None;
    assert_eq!(
        voltar_com(&mut b.pc, &b.raiz).unwrap(),
        Some(Andamento::Reiniciar)
    );
    b.pc.reiniciar();
    b.pc.vale.hags = None;
    let a = voltar_com(&mut b.pc, &b.raiz).unwrap();
    assert!(
        matches!(&a, Some(Andamento::Voltou(Some(m))) if m.contains("não é o de antes")),
        "{a:?}"
    );
    b.registro_igual();
}

#[test]
fn reg_de_volta_tem_o_formato_do_windows() {
    let a = |chave: &str, valor: &str, dword: Option<u32>| Antes {
        local: Local {
            raiz: Raiz::Hklm,
            chave: chave.into(),
            valor: valor.into(),
            item: None,
        },
        dword,
        ausentes: Vec::new(),
    };
    let t = texto_reg(&[a(DEVICE_GUARD, VBS, Some(1)), a(VIDEO, "HwSchMode", None)]);
    assert_eq!(
        t,
        "Windows Registry Editor Version 5.00\r\n\
         \r\n[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\DeviceGuard]\r\n\
         \"EnableVirtualizationBasedSecurity\"=dword:00000001\r\n\
         \r\n[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers]\r\n\
         \"HwSchMode\"=-\r\n"
    );
}

#[test]
fn com_campanha_aberta_so_passa_o_que_le_ou_volta() {
    let precisa = |a: &str| {
        let v: Vec<String> = a.split(' ').map(str::to_owned).collect();
        precisa_do_original(&v)
    };
    for a in [
        "ligar hags",
        "auto todos",
        "ambiente aplicar",
        "ambiente ida-e-volta",
        "checar",
        "calibrar",
        "capturar base",
    ] {
        assert!(precisa(a), "{a}");
    }
    for a in [
        "voltar",
        "estado",
        "conferir",
        "auto todos --plano",
        "ambiente plano",
        "reinicio continuar",
        "relatorio",
    ] {
        assert!(!precisa(a), "{a}");
    }
}

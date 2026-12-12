//! Trava de anticheat dos candidatos que desligam uma proteção do Windows ou
//! da CPU: nada é desligado se um jogo instalado exigir a proteção, e "não
//! sei" conta como exigência.
//!
//! Confirmar é uma **fonte oficial dizer que a proteção não é exigida**. Uma
//! lista de requisitos que não a cita não diz isso, e até 2026-12-12 nenhuma
//! fonte lida diz: por isso [`EXIGENCIAS`] não tem coluna de liberação, e
//! qualquer anticheat instalado mantém toda proteção ligada. Para liberar
//! uma, a tabela precisa antes da frase da fonte.
//!
//! [`levantar`] só lê: jogos instalados (nunca a pasta de um jogo aberto) e
//! serviços registrados. Um anticheat instalado sem jogo conhecido também
//! conta, e o que a varredura não conseguiu ler trava como falha.

use nv_tuner::deteccao::facts::analisar_com_lista_de_processos;
use nv_tuner::deteccao::{
    AnaliseJogo, DetectedGame, GameTraits, Lacunas, ProcessosDoSistema, RelatorioVarredura,
    ServicosSistema, listar_processos, varrer_bibliotecas,
};
use nv_tuner::nucleo::BaseJogos;
use nv_tuner::nucleo::jogos::Anticheat;

/// O que um candidato pode desligar e um anticheat pode exigir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protecao {
    /// Segurança baseada em virtualização.
    Vbs,
    /// Integridade de memória.
    Hvci,
    /// Mitigações de CPU (Spectre v2 e Meltdown).
    MitigacoesCpu,
}

impl Protecao {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Vbs => "VBS",
            Self::Hvci => "integridade de memória (HVCI)",
            Self::MitigacoesCpu => "mitigações de CPU (Spectre/Meltdown)",
        }
    }
}

/// O que se sabe de um anticheat.
struct Exigencia {
    /// Nome igual ao de `nv-tuner/data/anticheats.toml`, quando está lá.
    nome: &'static str,
    /// Serviços do anticheat (nome exato).
    servicos: &'static [&'static str],
    /// Prefixos de serviço.
    prefixos: &'static [&'static str],
    /// Exigido, segundo a fonte.
    exige: &'static [Protecao],
    /// Fonte oficial dos requisitos; vazia = nenhuma encontrada.
    fonte: &'static str,
}

use Protecao::{Hvci, Vbs};

/// Lido nas fontes oficiais em 2026-12-12.
const EXIGENCIAS: [Exigencia; 14] = [
    Exigencia {
        nome: "Riot Vanguard",
        servicos: &["vgk", "vgc"],
        prefixos: &[],
        exige: &[Vbs, Hvci],
        fonte: "https://support.riotgames.com/en-us/riot/performance/vanguard-security-requirements",
    },
    Exigencia {
        nome: "FACEIT",
        servicos: &[],
        prefixos: &["FACEIT"],
        exige: &[Vbs],
        fonte: "https://support.faceit.com/hc/en-us/articles/23117181142556",
    },
    // Os requisitos extras são ligados por cada jogo: a fonte não diz quais.
    Exigencia {
        nome: "Easy Anti-Cheat",
        servicos: &["EasyAntiCheat", "EasyAntiCheat_EOS"],
        prefixos: &[],
        exige: &[],
        fonte: "https://easy.ac/support/articles/additional-security-requirements",
    },
    // "VBS Capable" e "HVCI Capable": não diz se precisam estar ligados.
    Exigencia {
        nome: "EA Javelin",
        servicos: &["EAAntiCheatService"],
        prefixos: &[],
        exige: &[],
        fonte: "https://www.ea.com/games/battlefield/battlefield-6/news/get-ready-for-battlefield-6",
    },
    Exigencia {
        nome: "Ricochet",
        servicos: &[],
        prefixos: &[],
        exige: &[],
        fonte: "https://support.activision.com/articles/trusted-platform-module-and-secure-boot",
    },
    Exigencia {
        nome: "NetEase Game Security",
        servicos: &[],
        prefixos: &[],
        exige: &[],
        fonte: "https://store.steampowered.com/app/2767030/Marvel_Rivals/",
    },
    sem_fonte("BattlEye", &["BEService", "BEDaisy"], &[]),
    sem_fonte("Elytra", &["Elytra.Service"], &["elytra_"]),
    sem_fonte("ACE (Tencent)", &["ACE-BASE"], &[]),
    sem_fonte("nProtect GameGuard", &[], &[]),
    sem_fonte("XIGNCODE3", &[], &["xhunter"]),
    sem_fonte("VAC", &[], &[]),
    sem_fonte("Blizzard", &[], &[]),
    sem_fonte("próprio do jogo", &[], &[]),
];

const fn sem_fonte(
    nome: &'static str,
    servicos: &'static [&'static str],
    prefixos: &'static [&'static str],
) -> Exigencia {
    Exigencia {
        nome,
        servicos,
        prefixos,
        exige: &[],
        fonte: "",
    }
}

/// Anticheats de um jogo da base curada, com os nomes de [`EXIGENCIAS`].
fn do_curado(a: Anticheat) -> &'static [&'static str] {
    match a {
        Anticheat::Vac => &["VAC"],
        Anticheat::Vanguard => &["Riot Vanguard"],
        Anticheat::Eac => &["Easy Anti-Cheat"],
        Anticheat::Battleye => &["BattlEye"],
        Anticheat::EacBattleye => &["Easy Anti-Cheat", "BattlEye"],
        Anticheat::Ricochet => &["Ricochet"],
        Anticheat::Blizzard => &["Blizzard"],
        Anticheat::Netease => &["NetEase Game Security"],
        Anticheat::Proprio => &["próprio do jogo"],
    }
}

/// Um anticheat encontrado e onde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Achado {
    pub anticheat: String,
    /// Nome do jogo ou `serviço <nome>`.
    pub onde: String,
}

/// O que está instalado neste PC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Levantamento {
    /// Jogos conferidos (com e sem anticheat).
    pub jogos: Vec<String>,
    pub achados: Vec<Achado>,
    /// O que não deu para conferir; qualquer falha trava tudo.
    pub falhas: Vec<String>,
}

impl Levantamento {
    fn achar(&mut self, anticheat: &str, onde: &str) {
        let a = Achado {
            anticheat: anticheat.to_owned(),
            onde: onde.to_owned(),
        };
        if !self.achados.contains(&a) {
            self.achados.push(a);
        }
    }

    /// Por que estas proteções não podem ser desligadas aqui. Vazio = podem.
    pub fn impedimentos(&self, desliga: &[Protecao]) -> Vec<String> {
        if desliga.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<String> = self
            .falhas
            .iter()
            .map(|f| format!("não deu para conferir os jogos instalados: {f}"))
            .collect();
        for a in &self.achados {
            let e = EXIGENCIAS.iter().find(|e| e.nome == a.anticheat);
            for p in desliga {
                let nome = p.nome();
                let onde = format!("{} ({})", a.anticheat, a.onde);
                match e {
                    Some(e) if e.exige.contains(p) => {
                        v.push(format!("{onde} exige {nome}: {}", e.fonte));
                    }
                    Some(e) if !e.fonte.is_empty() => v.push(format!(
                        "{onde}: a fonte oficial não diz que dá para desligar {nome}: {}",
                        e.fonte
                    )),
                    _ => v.push(format!(
                        "{onde}: sem fonte oficial que diga que dá para desligar {nome}"
                    )),
                }
            }
        }
        v
    }
}

/// Junta os anticheats de um jogo analisado: os da pasta e do launcher, e o
/// da base curada (por qualquer exe do jogo).
fn somar_jogo(l: &mut Levantamento, j: &DetectedGame, t: &GameTraits, base: &BaseJogos) {
    let mut nomes: Vec<&str> = t.anticheats.iter().map(|a| a.nome.as_str()).collect();
    if j.exige_vanguard {
        nomes.push("Riot Vanguard");
    }
    let exes = t
        .exe_principal
        .iter()
        .chain(t.candidatos_exe.iter().map(|c| &c.caminho))
        .chain(&j.exe_indicado)
        .chain(&j.exe_sugerido);
    let curados: Vec<&str> = exes
        .filter_map(|e| base.casar(&e.to_string_lossy(), j.steam_appid()))
        .chain(
            j.steam_appid()
                .into_iter()
                .flat_map(|id| base.jogos_por_appid(id)),
        )
        .flat_map(|c| do_curado(c.anticheat).iter().copied())
        .collect();
    nomes.extend(curados);
    if nomes.is_empty() && t.listagem_truncada {
        l.falhas.push(format!(
            "{}: pasta grande demais para ler inteira, anticheat desconhecido",
            j.nome
        ));
        return;
    }
    for n in nomes {
        l.achar(n, &j.nome);
    }
    l.jogos.push(j.nome.clone());
}

/// Anticheats com serviço registrado, com ou sem jogo conhecido.
fn somar_servicos(l: &mut Levantamento, servicos: &ServicosSistema) {
    if servicos.servicos.is_empty() {
        l.falhas
            .push("lista de serviços do Windows ilegível".into());
        return;
    }
    for e in &EXIGENCIAS {
        let exatos = e.servicos.iter().filter_map(|s| servicos.exato(s));
        let prefixos = e.prefixos.iter().flat_map(|p| servicos.com_prefixo(p));
        for s in exatos.chain(prefixos) {
            l.achar(e.nome, &format!("serviço {}", s.nome));
        }
    }
}

/// O que a varredura não leu pode ser o jogo que exige a proteção.
fn somar_falhas(l: &mut Levantamento, rel: &RelatorioVarredura) {
    let falhas = rel.falhas.iter();
    l.falhas
        .extend(falhas.map(|f| format!("{}: {}", f.launcher, f.erro)));
    l.falhas.extend_from_slice(&rel.lacunas);
}

/// Lê os jogos e serviços deste PC. Só lê, e nunca a pasta de um jogo aberto
/// (que vira falha: sem ler, não dá para saber).
pub fn levantar() -> Levantamento {
    let mut l = Levantamento::default();
    let lacunas = Lacunas::default();
    let servicos = ServicosSistema::ler_com(&lacunas);
    l.falhas.extend(lacunas.tomar());
    somar_servicos(&mut l, &servicos);
    let base = match BaseJogos::embutida() {
        Ok(b) => b,
        Err(e) => {
            l.falhas.push(format!("regras/jogos.toml: {e}"));
            return l;
        }
    };
    let rel = varrer_bibliotecas();
    somar_falhas(&mut l, &rel);
    let processos = match listar_processos() {
        Ok(p) => p,
        Err(e) => {
            l.falhas.push(e.to_string());
            return l;
        }
    };
    for j in &rel.jogos {
        match analisar_com_lista_de_processos(
            j,
            &servicos,
            &[],
            &processos,
            &ProcessosDoSistema,
            &mut None,
        ) {
            Ok((AnaliseJogo::Analisado(t), resolvido)) => {
                somar_jogo(&mut l, resolvido.as_ref().unwrap_or(j), &t, &base);
            }
            Ok((AnaliseJogo::EmExecucao { exes }, _)) => {
                l.falhas
                    .push(format!("{} aberto ({}): feche-o", j.nome, exes.join(", ")));
            }
            Err(_) => l.falhas.push(format!(
                "{}: análise adiada (jogo possivelmente aberto)",
                j.nome
            )),
        }
    }
    l
}

#[cfg(test)]
mod testes {
    use nv_tuner::deteccao::registro::Servico;

    use super::Protecao::MitigacoesCpu;
    use super::*;

    const TODAS: [Protecao; 3] = [Vbs, Hvci, MitigacoesCpu];

    fn com(anticheat: &str) -> Levantamento {
        let mut l = Levantamento::default();
        l.achar(anticheat, "jogo");
        l
    }

    fn servicos(nomes: &[&str]) -> ServicosSistema {
        ServicosSistema {
            servicos: nomes
                .iter()
                .map(|n| Servico {
                    nome: (*n).to_owned(),
                    tipo: Some(1),
                })
                .collect(),
        }
    }

    #[test]
    fn todo_anticheat_trava_toda_protecao() {
        // Nenhuma fonte diz que uma proteção não é exigida, e não citá-la não
        // conta: nem para quem publica a lista de requisitos.
        let nomes = EXIGENCIAS.iter().map(|e| e.nome);
        for a in nomes.chain(["Anticheat fora da tabela"]) {
            for p in TODAS {
                assert_eq!(com(a).impedimentos(&[p]).len(), 1, "{a}: {}", p.nome());
            }
        }
        // Exigido e sem confirmação não se confundem na mensagem.
        let v = com("Riot Vanguard").impedimentos(&TODAS);
        let exige: Vec<bool> = v.iter().map(|m| m.contains(" exige ")).collect();
        assert_eq!(exige, [true, true, false]);
        assert!(v.iter().all(|m| m.contains("support.riotgames.com")));
        // Jogo sem anticheat não impede nada.
        assert!(Levantamento::default().impedimentos(&TODAS).is_empty());
    }

    #[test]
    fn o_que_nao_deu_para_conferir_trava_tudo() {
        let mut l = Levantamento::default();
        somar_servicos(&mut l, &ServicosSistema::default());
        let rel = RelatorioVarredura {
            falhas: vec![nv_tuner::deteccao::FalhaScanner {
                launcher: nv_tuner::deteccao::Launcher::Steam,
                erro: "negado".into(),
            }],
            lacunas: vec![r"E:\Jogos: unidade ausente".into()],
            ..RelatorioVarredura::default()
        };
        somar_falhas(&mut l, &rel);
        for p in TODAS {
            assert_eq!(l.impedimentos(&[p]).len(), 3);
        }
        // Quem não desliga proteção (HAGS) não depende da trava.
        assert!(l.impedimentos(&[]).is_empty());
    }

    #[test]
    fn servico_do_anticheat_conta_sem_jogo_conhecido() {
        let mut l = Levantamento::default();
        somar_servicos(&mut l, &servicos(&["Tcpip", "VGK", "xhunter1", "FACEIT"]));
        let nomes: Vec<&str> = l.achados.iter().map(|a| a.anticheat.as_str()).collect();
        assert_eq!(nomes, ["Riot Vanguard", "FACEIT", "XIGNCODE3"]);
        assert!(l.falhas.is_empty());
    }

    #[test]
    fn jogo_da_base_curada_conta_por_qualquer_exe_ou_appid() {
        let base = BaseJogos::embutida().unwrap();
        let vazio = std::env::temp_dir().join(format!("nvt-trava-{}", std::process::id()));
        std::fs::create_dir_all(&vazio).unwrap();
        let analisar = |j: &DetectedGame| {
            let mut t = nv_tuner::deteccao::facts::analisar(j, &servicos(&["Tcpip"]));
            t.listagem_truncada = true;
            let mut l = Levantamento::default();
            somar_jogo(&mut l, j, &t, &base);
            l
        };
        let jogo = |launcher| DetectedGame::new(launcher, "Jogo", &vazio);
        use nv_tuner::deteccao::Launcher::{Epic, Riot, Steam};

        let mut lol = jogo(Riot);
        lol.exe_indicado = Some(vazio.join("League of Legends.exe"));
        assert_eq!(analisar(&lol).achados[0].anticheat, "Riot Vanguard");
        let mut riot = jogo(Riot);
        riot.exige_vanguard = true;
        assert_eq!(analisar(&riot).achados[0].anticheat, "Riot Vanguard");
        let cs2 = jogo(Steam).with_app_id("730");
        assert_eq!(analisar(&cs2).achados[0].anticheat, "VAC");
        // Pasta lida pela metade e nada conhecido: não dá para saber.
        let outro = analisar(&jogo(Epic));
        assert!(outro.achados.is_empty() && outro.falhas.len() == 1);
        std::fs::remove_dir_all(&vazio).unwrap();
    }

    #[test]
    fn todo_servico_de_anticheat_do_app_esta_na_trava() {
        let toml = nv_tuner::deteccao::facts::anticheat::ANTICHEATS_TOML;
        let citados: Vec<&str> = toml
            .lines()
            .filter(|l| l.starts_with("servicos") || l.starts_with("prefixos_servico"))
            .flat_map(|l| l.split('"').skip(1).step_by(2))
            .collect();
        assert!(citados.len() >= 8);
        for s in citados {
            let mut l = Levantamento::default();
            somar_servicos(&mut l, &servicos(&[s]));
            assert_eq!(l.achados.len(), 1, "{s}");
        }
    }
}

//! Trava de anticheat dos candidatos que desligam uma proteção do Windows ou
//! da CPU.
//!
//! **Bloqueio.** Uma proteção só é bloqueada quando um anticheat instalado a
//! **exige**, e quem diz isso é uma fonte oficial registrada em
//! [`EXIGENCIAS`]. Hoje: o Riot Vanguard exige VBS e HVCI, e o FACEIT exige a
//! VBS. O bloqueio recusa o candidato ([`Levantamento::impedimentos`]).
//!
//! **Aviso.** Anticheat instalado sem essa exigência na tabela (a fonte não
//! diz, a entrada não tem fonte ou o anticheat nem está na tabela) não
//! bloqueia: gera um aviso com o anticheat e onde ele foi achado
//! ([`Levantamento::avisos`]). Quem mede decide com o aviso na frente. A
//! regra é do dono do projeto (15/12/2026); antes, qualquer anticheat
//! instalado mantinha toda proteção ligada, porque "não sei" contava como
//! exigência. Para uma proteção passar a ser bloqueada por um anticheat, a
//! tabela precisa antes da frase da fonte oficial que a exige.
//!
//! **O que não deu para conferir trava tudo.** Falha da varredura (launcher
//! ilegível, pasta grande demais, jogo aberto, lista de serviços ilegível)
//! bloqueia qualquer candidato que desligue proteção: o que não foi lido pode
//! ser justamente o jogo que exige.
//!
//! **VBS e HVCI.** A HVCI roda sobre a VBS: desligar a VBS desliga a HVCI
//! junto. Por isso quem desliga a VBS é bloqueado se algum anticheat exigir a
//! VBS **ou** a HVCI, e quem desliga só a HVCI (mantém a VBS) é bloqueado só
//! se algum exigir a HVCI. Com o FACEIT instalado, o `hvci-0` passa (com
//! aviso) e o `vbs-0` não.
//!
//! [`levantar`] só lê: jogos instalados (nunca a pasta de um jogo aberto) e
//! serviços registrados. Um anticheat instalado sem jogo conhecido também
//! conta, pela entrada dele na tabela.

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
    /// O que a fonte oficial diz que ele **exige**: só estas proteções são
    /// bloqueadas por ele. Vazia = a fonte não diz (ou não há fonte), e o
    /// anticheat instalado só gera aviso.
    exige: &'static [Protecao],
    /// Fonte oficial dos requisitos; vazia = nenhuma encontrada.
    fonte: &'static str,
}

use Protecao::{Hvci, Vbs};

/// Exigências por anticheat, lidas nas fontes oficiais em 2026-12-12. Uma
/// entrada só ganha proteção em `exige` com a frase da fonte que a exige; a
/// fonte que lista requisitos sem citar a proteção, ou diz "capaz" sem dizer
/// "ligada", fica com `exige` vazio. Um anticheat fora da tabela, ou uma
/// entrada sem fonte, gera aviso, nunca bloqueio.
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

    /// Por que estas proteções não podem ser desligadas aqui: um anticheat
    /// instalado as exige (segundo a fonte da tabela) ou algo não deu para
    /// conferir. Vazio = podem; os avisos ficam em [`Self::avisos`].
    pub fn impedimentos(&self, desliga: &[Protecao]) -> Vec<String> {
        let desliga = desligadas(desliga);
        if desliga.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<String> = self
            .falhas
            .iter()
            .map(|f| format!("não deu para conferir os jogos instalados: {f}"))
            .collect();
        for a in &self.achados {
            let Some(e) = exigencia(&a.anticheat) else {
                continue;
            };
            for p in desliga.iter().filter(|p| e.exige.contains(p)) {
                v.push(format!(
                    "{} ({}) exige {}: {}",
                    a.anticheat,
                    a.onde,
                    p.nome(),
                    e.fonte
                ));
            }
        }
        v
    }

    /// O que o dono do PC deve saber e não impede: cada anticheat instalado
    /// sem exigência registrada para alguma destas proteções, com onde foi
    /// achado e o que a tabela sabe dele. Vazio = nada a avisar.
    pub fn avisos(&self, desliga: &[Protecao]) -> Vec<String> {
        let desliga = desligadas(desliga);
        let mut v = Vec::new();
        let mut vistos: Vec<&str> = Vec::new();
        for a in &self.achados {
            let nome = a.anticheat.as_str();
            if vistos.contains(&nome) {
                continue;
            }
            vistos.push(nome);
            let e = exigencia(nome);
            let sem: Vec<&str> = (desliga.iter())
                .filter(|p| !e.is_some_and(|e| e.exige.contains(p)))
                .map(|p| p.nome())
                .collect();
            if sem.is_empty() {
                continue;
            }
            let onde: Vec<&str> = (self.achados.iter())
                .filter(|x| x.anticheat == nome)
                .map(|x| x.onde.as_str())
                .collect();
            let sem = juntar(&sem);
            let motivo = match e {
                Some(e) if !e.fonte.is_empty() => {
                    format!("não há exigência de {sem} na fonte oficial: {}", e.fonte)
                }
                Some(_) => format!("sem fonte oficial sobre {sem}"),
                None => format!("fora da tabela de exigências, sem fonte oficial sobre {sem}"),
            };
            v.push(format!("{nome} ({}): {motivo}", onde.join("; ")));
        }
        v
    }
}

/// A entrada de um anticheat na tabela, pelo nome.
fn exigencia(nome: &str) -> Option<&'static Exigencia> {
    EXIGENCIAS.iter().find(|e| e.nome == nome)
}

/// As proteções que desligar `desliga` desliga de fato: a HVCI roda sobre a
/// VBS, então sem a VBS ela vai junto.
fn desligadas(desliga: &[Protecao]) -> Vec<Protecao> {
    let mut v = desliga.to_vec();
    if v.contains(&Vbs) && !v.contains(&Hvci) {
        v.push(Hvci);
    }
    v
}

/// `a`, `a e b` ou `a, b e c`.
fn juntar(nomes: &[&str]) -> String {
    match nomes {
        [] => String::new(),
        [so] => (*so).to_owned(),
        [resto @ .., ultimo] => format!("{} e {ultimo}", resto.join(", ")),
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

    /// O que cada candidato com reinício desliga (`nvt-medir reinicio`).
    const VBS_0: [Protecao; 2] = [Vbs, Hvci];
    const HVCI_0: [Protecao; 1] = [Hvci];
    const MITIGACOES_CPU_0: [Protecao; 1] = [MitigacoesCpu];

    /// Só o que a fonte oficial diz que exige bloqueia: hoje, o Vanguard (VBS
    /// e HVCI) e o FACEIT (VBS). Mexer na tabela sem a frase da fonte quebra
    /// este teste, de propósito.
    #[test]
    fn so_o_que_a_fonte_diz_que_exige_bloqueia() {
        let exigem: Vec<(&str, &[Protecao])> = EXIGENCIAS
            .iter()
            .filter(|e| !e.exige.is_empty())
            .map(|e| (e.nome, e.exige))
            .collect();
        assert_eq!(
            exigem,
            [("Riot Vanguard", &[Vbs, Hvci][..]), ("FACEIT", &[Vbs][..])]
        );
        for e in EXIGENCIAS.iter().filter(|e| !e.exige.is_empty()) {
            assert!(e.fonte.starts_with("https://"), "{}", e.nome);
        }
        // Qualquer outro anticheat instalado, na tabela ou fora dela, não
        // bloqueia nada, qualquer que seja a proteção.
        let nomes = EXIGENCIAS
            .iter()
            .filter(|e| e.exige.is_empty())
            .map(|e| e.nome);
        for a in nomes.chain(["Anticheat fora da tabela"]) {
            for p in TODAS {
                assert!(com(a).impedimentos(&[p]).is_empty(), "{a}: {}", p.nome());
            }
        }
    }

    #[test]
    fn vanguard_bloqueia_vbs_0_e_hvci_0() {
        let l = com("Riot Vanguard");
        let v = l.impedimentos(&VBS_0);
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v[0].contains("Riot Vanguard (jogo) exige VBS"), "{v:?}");
        assert!(
            v[1].contains("exige integridade de memória (HVCI)"),
            "{v:?}"
        );
        assert!(v.iter().all(|m| m.contains("support.riotgames.com")));
        let v = l.impedimentos(&HVCI_0);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(
            v[0].contains("exige integridade de memória (HVCI)"),
            "{v:?}"
        );
        // Exige VBS e HVCI, nada de CPU: passa, e o aviso diz o que a fonte
        // não cobre.
        assert!(l.impedimentos(&MITIGACOES_CPU_0).is_empty());
        let a = l.avisos(&MITIGACOES_CPU_0);
        assert_eq!(a.len(), 1, "{a:?}");
        assert!(a[0].starts_with("Riot Vanguard (jogo): não há exigência de mitigações de CPU"));
        // Bloqueado em tudo o que a fonte exige: nada a avisar.
        assert!(l.avisos(&VBS_0).is_empty() && l.avisos(&HVCI_0).is_empty());
    }

    #[test]
    fn faceit_bloqueia_vbs_0_e_deixa_hvci_0_com_aviso() {
        let l = com("FACEIT");
        // Sem a VBS a HVCI vai junto, mas só a VBS é exigida.
        let v = l.impedimentos(&VBS_0);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].contains("FACEIT (jogo) exige VBS"), "{v:?}");
        assert!(v[0].contains("support.faceit.com"), "{v:?}");
        // O hvci-0 mantém a VBS.
        assert!(l.impedimentos(&HVCI_0).is_empty());
        let a = l.avisos(&HVCI_0);
        assert_eq!(a.len(), 1, "{a:?}");
        assert!(a[0].starts_with("FACEIT (jogo): não há exigência de integridade de memória"));
        assert!(a[0].contains("support.faceit.com"), "{a:?}");
    }

    #[test]
    fn desligar_a_vbs_desliga_a_hvci_junto() {
        // A dependência vale na trava, sem depender de quem a chama listar
        // as duas.
        assert_eq!(desligadas(&[Vbs]), [Vbs, Hvci]);
        assert_eq!(desligadas(&VBS_0), [Vbs, Hvci]);
        assert_eq!(desligadas(&HVCI_0), [Hvci]);
        assert_eq!(com("Riot Vanguard").impedimentos(&[Vbs]).len(), 2);
        assert_eq!(com("FACEIT").impedimentos(&[Vbs]).len(), 1);
        // Mas a HVCI sozinha não leva a VBS.
        assert!(com("FACEIT").impedimentos(&[Hvci]).is_empty());
    }

    #[test]
    fn anticheat_sem_exigencia_na_tabela_so_avisa() {
        // Com fonte que não diz, sem fonte e fora da tabela, em cada candidato.
        let casos = [
            ("Easy Anti-Cheat", "não há exigência de", "easy.ac"),
            ("BattlEye", "sem fonte oficial sobre", ""),
            (
                "Anticheat fora da tabela",
                "fora da tabela de exigências",
                "",
            ),
        ];
        for (nome, texto, fonte) in casos {
            for (candidato, desliga) in [
                ("vbs-0", &VBS_0[..]),
                ("hvci-0", &HVCI_0[..]),
                ("mitigacoes-cpu-0", &MITIGACOES_CPU_0[..]),
            ] {
                let l = com(nome);
                assert!(l.impedimentos(desliga).is_empty(), "{nome}: {candidato}");
                let a = l.avisos(desliga);
                assert_eq!(a.len(), 1, "{nome}: {candidato}: {a:?}");
                assert!(a[0].starts_with(&format!("{nome} (jogo): ")), "{a:?}");
                assert!(a[0].contains(texto) && a[0].contains(fonte), "{a:?}");
            }
        }
        // O aviso lista as proteções que o candidato desliga.
        let a = com("Easy Anti-Cheat").avisos(&VBS_0);
        assert!(
            a[0].contains("VBS e integridade de memória (HVCI)"),
            "{a:?}"
        );
        let a = com("Easy Anti-Cheat").avisos(&[Vbs, Hvci, MitigacoesCpu]);
        assert!(
            a[0].contains("VBS, integridade de memória (HVCI) e mitigações"),
            "{a:?}"
        );
    }

    #[test]
    fn o_aviso_junta_onde_o_anticheat_foi_achado() {
        let mut l = Levantamento::default();
        for onde in ["Jogo A", "Jogo B", "serviço EasyAntiCheat"] {
            l.achar("Easy Anti-Cheat", onde);
        }
        l.achar("BattlEye", "Jogo A");
        // Achado repetido não duplica.
        l.achar("BattlEye", "Jogo A");
        let a = l.avisos(&HVCI_0);
        assert_eq!(a.len(), 2, "{a:?}");
        assert!(a[0].starts_with("Easy Anti-Cheat (Jogo A; Jogo B; serviço EasyAntiCheat): "));
        assert!(a[1].starts_with("BattlEye (Jogo A): "), "{a:?}");
        assert!(l.impedimentos(&HVCI_0).is_empty());
    }

    #[test]
    fn bloqueio_e_aviso_do_mesmo_pc_se_somam() {
        let mut l = Levantamento::default();
        l.achar("FACEIT", "serviço FACEIT");
        l.achar("Easy Anti-Cheat", "Jogo A");
        let v = l.impedimentos(&VBS_0);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(
            v[0].starts_with("FACEIT (serviço FACEIT) exige VBS"),
            "{v:?}"
        );
        // O aviso do EAC segue, e o do FACEIT é só da HVCI, que ele não exige.
        let a = l.avisos(&VBS_0);
        assert_eq!(a.len(), 2, "{a:?}");
        assert!(a[0].starts_with("FACEIT (serviço FACEIT): não há exigência de integridade"));
        assert!(a[1].starts_with("Easy Anti-Cheat (Jogo A): "), "{a:?}");
    }

    #[test]
    fn sem_anticheat_nem_bloqueia_nem_avisa() {
        let mut l = Levantamento::default();
        for desliga in [&VBS_0[..], &HVCI_0, &MITIGACOES_CPU_0, &TODAS] {
            assert!(l.impedimentos(desliga).is_empty());
            assert!(l.avisos(desliga).is_empty());
        }
        // Jogos conferidos, nenhum com anticheat.
        l.jogos.push("Jogo sem anticheat".into());
        assert!(l.impedimentos(&TODAS).is_empty() && l.avisos(&TODAS).is_empty());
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
        for desliga in [&VBS_0[..], &HVCI_0, &MITIGACOES_CPU_0] {
            assert_eq!(l.impedimentos(desliga).len(), 3);
        }
        // A falha trava mesmo quando o anticheat achado não exige nada, e o
        // aviso segue à parte.
        l.achar("Easy Anti-Cheat", "jogo");
        assert_eq!(l.impedimentos(&HVCI_0).len(), 3);
        assert_eq!(l.avisos(&HVCI_0).len(), 1);
        // Quem não desliga proteção (HAGS) não depende da trava.
        assert!(l.impedimentos(&[]).is_empty());
        assert!(l.avisos(&[]).is_empty());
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

//! `nvt-medir reinicio`: candidatos que só valem depois de **reiniciar o PC**
//! (VBS, HVCI, mitigações de CPU e HAGS).
//!
//! ```text
//! nvt-medir reinicio plano [candidatos…]      só lê: o que dá para medir neste PC, quantos
//!                                             boots, quanto tempo e como voltar
//! nvt-medir reinicio iniciar <candidatos…> [--semente N] [--sozinho]
//!                                             grava o primeiro lado e pede o reinício
//! nvt-medir reinicio confirmar <campanha> [--semente N] [--sozinho]
//!                                             só a confirmação, em boots novos, de que o
//!                                             original é melhor, como uma descoberta já mostrou
//! nvt-medir reinicio continuar                depois de cada reinício: confere, mede o boot e
//!                                             grava o lado seguinte
//! nvt-medir voltar                            desiste e volta ao original, em qualquer ponto
//! ```
//!
//! **O kit só reinicia o PC com `--sozinho`.** Sem ele, grava o próximo lado,
//! pede o reinício e termina; quem roda decide quando. Com ele, um comando só
//! vai até o fim, com uma tarefa de logon: veja [`sozinho`].
//!
//! **Um boot é uma unidade.** Cada boot mede um lado só (a base ou um
//! candidato): [`SESSOES_BOOT`] sessões válidas por API, resumidas pela
//! mediana. Dez sessões no mesmo boot não são dez provas: a régua de sempre
//! (`relatorio.rs`: 4 contra 4, ganho ≥ 2 % sem piora, confirmado em mais 4
//! contra 4) conta **boots**. Não há corte nem rodada limítrofe.
//!
//! **Diferença entre boots não vira ganho.** Os lados vão em blocos (a base e
//! cada candidato uma vez), na ordem sorteada e depois invertida; toda
//! medição começa entre [`ESPERA_S`] e [`LIMITE_S`] segundos depois do boot e
//! aquece igual; e a campanha para se o Windows, o driver, a GPU, a tela ou o
//! commit mudarem. O relatório mostra quanto a base variou entre boots.
//!
//! **Confirmar o original.** O kit só confirma sozinho o candidato que
//! melhorou sem piora. Quando a descoberta mostrou o contrário (o original
//! melhor que o candidato), o `confirmar` repete a mesma comparação numa
//! campanha só de confirmação ([`Alvo`]), no mesmo PC, com a mesma cena e as
//! mesmas regras, e o relatório lê as duas no sentido “original contra
//! candidato”. A campanha da descoberta só é lida.
//!
//! **Sem piora.** O relatório diz, de cada candidato, `sem piora: sim`,
//! `não (métrica e API que pioraram)` ou `indeterminado (motivo)`
//! ([`SemPiora`]): a regra de piora de sempre (`Piora` ou `Misto`), por API,
//! sobre os boots da descoberta e, se houve, os da confirmação. É o segundo
//! caminho de entrada da régua (fonte oficial a favor mais medição sem
//! piora): não pede boots a mais, não muda a decisão e não grava nada em
//! `regras/`. Também vai para o `sem_piora` do `campanha.json`.
//!
//! **Gravar não é valer.** Depois do reinício, o registro e o estado efetivo
//! ([`Efetivo`]) têm de ser exatamente os do lado: um ajuste que não pegou
//! (trava de UEFI, política) para a campanha em vez de medir a coisa errada.
//!
//! **Trava de anticheat.** Uma proteção só não é desligada se um anticheat
//! instalado a exige, segundo uma fonte oficial registrada, ou se algo não deu
//! para conferir ([`Levantamento::impedimentos`]); é conferida no começo e a
//! cada boot. Anticheat instalado sem essa exigência na tabela não bloqueia:
//! vira aviso ([`Levantamento::avisos`]), no `plano` e no começo do `iniciar`
//! e do `confirmar`, antes de qualquer gravação (e, com `--sozinho`, antes da
//! contagem do primeiro reinício). Detalhes em `nvt-ambiente`, `trava.rs`.
//!
//! **Volta.** Os originais vão para o disco antes de cada gravação, com o
//! mesmo motor do Desfazer tudo do app, e também num `voltar.reg`.
//! `nvt-medir voltar` desfaz em qualquer ponto, mesmo quando a trava ou a
//! identidade do PC recusam continuar; se o boot ainda tem um lado valendo,
//! pede mais um reinício e confere.
//!
//! **Queda de energia.** O Windows segura a escrita do registro na memória,
//! e uma queda pode trazer de volta o lado anterior. Por isso cada gravação
//! é descarregada para o disco ([`Pc::descarregar`]) antes de a campanha a
//! dar por feita, e o registro é comparado com o de antes da campanha, não
//! com o que ela acha que falta desfazer ([`Campanha::reaver`]).
//!
//! Tudo fica em `local/medicao/reinicio/`: `estado.json` (a campanha em
//! andamento) e `<carimbo>/` (um `boot-NN/` por boot, `voltar.reg`,
//! `relatorio.txt` e, no fim, `campanha.json`). Nada é gravado em `regras/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nvt_ambiente::sistema::{
    self, AjusteSistema, Anterior, Local, OriginalSistema, Sistema, SistemaReal,
};
use nvt_ambiente::{
    Efetivo, Estado, IdBoot, Levantamento, Protecao, Raiz, Vigilia, apagar_json,
    conferir_frametune, gravar_bytes, gravar_json, ler_json, recursos_de_hipervisor, vbs_travado,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use windows_sys::Win32::System::Registry::RegFlushKey;

use crate::ambiente::{self, interrupcao, pasta_ambiente};
use crate::auto::{self, BLOCOS, Sorteio};
use crate::estatistica::{ALFA_CONFIRMA, ALFA_DESCOBERTA};
use crate::relatorio::{
    self, Decisao, Efeito, EfeitoDeEstrato, Fases, GANHO_MINIMO, Grupo, METRICAS, SemPiora, Sessao,
    mediana,
};
use crate::sim::Simulador;
use crate::{PASTA, opcao};

mod sozinho;
mod vez;

/// Sessões válidas por API em cada boot.
const SESSOES_BOOT: u32 = 3;
/// A medição só começa com o PC ligado há este tempo, em segundos.
const ESPERA_S: u64 = 180;
/// Depois deste tempo ligado, o boot não se compara mais com os outros.
const LIMITE_S: u64 = 15 * 60;
const BASE: &str = "base";
/// Fases da agenda, com o limiar de cada uma.
const FASES: [(Fase, f64); 2] = [
    (Fase::Descoberta, ALFA_DESCOBERTA),
    (Fase::Confirmacao, ALFA_CONFIRMA),
];

const DEVICE_GUARD: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard";
const HVCI: &str =
    r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";
const MEMORIA: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const VIDEO: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const VBS: &str = "EnableVirtualizationBasedSecurity";

const FONTE_VBS: &str = "https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity";
const FONTE_CPU: &str = "https://support.microsoft.com/help/4073119";
const FONTE_HAGS: &str =
    "https://devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling/";

/// Um candidato que pede reinício.
struct Candidato {
    nome: &'static str,
    descricao: &'static str,
    /// (Chave no HKLM, valor, DWORD).
    ajustes: &'static [(&'static str, &'static str, u32)],
    /// Proteções que ele desliga (a trava de anticheat).
    desliga: &'static [Protecao],
    /// O que ele muda no estado efetivo.
    efeito: fn(&mut Efetivo),
    fonte: &'static str,
}

const CANDIDATOS: [Candidato; 5] = [
    Candidato {
        nome: "vbs-0",
        descricao: "VBS e integridade de memória desligadas",
        ajustes: &[(DEVICE_GUARD, VBS, 0), (HVCI, "Enabled", 0)],
        desliga: &[Protecao::Vbs, Protecao::Hvci],
        efeito: |e| {
            e.vbs = false;
            e.hvci = false;
        },
        fonte: FONTE_VBS,
    },
    // A VBS fica pedida de propósito: se o Windows a deixasse desligada sem o
    // HVCI, o candidato mediria as duas coisas.
    Candidato {
        nome: "hvci-0",
        descricao: "só a integridade de memória desligada (a VBS continua)",
        ajustes: &[(DEVICE_GUARD, VBS, 1), (HVCI, "Enabled", 0)],
        desliga: &[Protecao::Hvci],
        efeito: |e| e.hvci = false,
        fonte: FONTE_VBS,
    },
    Candidato {
        nome: "mitigacoes-cpu-0",
        descricao: "mitigações de Spectre v2 e Meltdown desligadas",
        ajustes: &[
            (MEMORIA, "FeatureSettingsOverride", 3),
            (MEMORIA, "FeatureSettingsOverrideMask", 3),
        ],
        desliga: &[Protecao::MitigacoesCpu],
        efeito: |e| {
            e.spectre_v2 = false;
            e.kva_shadow = false;
        },
        fonte: FONTE_CPU,
    },
    Candidato {
        nome: "hags-1",
        descricao: "agendamento de GPU por hardware (HAGS) desligado",
        ajustes: &[(VIDEO, "HwSchMode", 1)],
        desliga: &[],
        efeito: |e| e.hags = e.hags.map(|_| false),
        fonte: FONTE_HAGS,
    },
    Candidato {
        nome: "hags-2",
        descricao: "agendamento de GPU por hardware (HAGS) ligado",
        ajustes: &[(VIDEO, "HwSchMode", 2)],
        desliga: &[],
        efeito: |e| e.hags = e.hags.map(|_| true),
        fonte: FONTE_HAGS,
    },
];

impl Candidato {
    fn locais(&self) -> impl Iterator<Item = (Local, u32)> {
        self.ajustes.iter().map(|(chave, valor, para)| {
            let local = Local {
                raiz: Raiz::Hklm,
                chave: (*chave).to_owned(),
                valor: (*valor).to_owned(),
                item: None,
            };
            (local, *para)
        })
    }

    /// Estado efetivo com ele ligado.
    fn esperado(&self, original: &Efetivo) -> Efetivo {
        let mut e = *original;
        (self.efeito)(&mut e);
        e
    }
}

fn candidato(nome: &str) -> Result<&'static Candidato, String> {
    CANDIDATOS.iter().find(|c| c.nome == nome).ok_or_else(|| {
        let nomes: Vec<&str> = CANDIDATOS.iter().map(|c| c.nome).collect();
        format!(
            "candidato desconhecido “{nome}” (com reinício há: {})",
            nomes.join(", ")
        )
    })
}

/// Candidato de um lado da agenda; `None` = a base.
fn do_lado(lado: &str) -> Result<Option<&'static Candidato>, String> {
    if lado == BASE {
        Ok(None)
    } else {
        candidato(lado).map(Some)
    }
}

/// Registro que um lado pede; a base não pede nada.
fn pedido(lado: &str) -> Result<Vec<(Local, u32)>, String> {
    Ok(do_lado(lado)?.map_or_else(Vec::new, |c| c.locais().collect()))
}

/// Proteções que a lista desliga.
fn desliga(candidatos: &[String]) -> Result<Vec<Protecao>, String> {
    let mut v: Vec<Protecao> = Vec::new();
    for nome in candidatos {
        for p in candidato(nome)?.desliga {
            if !v.contains(p) {
                v.push(*p);
            }
        }
    }
    Ok(v)
}

/// O que não pode mudar entre dois boots de uma campanha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Maquina {
    windows: String,
    gpu: String,
    driver: String,
    tela: String,
    commit: String,
}

impl Maquina {
    /// O que mudou de `self` para `agora`.
    fn mudancas(&self, agora: &Self) -> Vec<String> {
        [
            ("Windows", &self.windows, &agora.windows),
            ("GPU", &self.gpu, &agora.gpu),
            ("driver", &self.driver, &agora.driver),
            ("tela", &self.tela, &agora.tela),
            ("commit", &self.commit, &agora.commit),
        ]
        .into_iter()
        .filter(|(_, antes, agora)| antes != agora)
        .map(|(nome, antes, agora)| format!("{nome} {antes} → {agora}"))
        .collect()
    }
}

/// O PC visto pela campanha (nos testes, um PC de mentira).
trait Pc {
    type S: Sistema;
    fn sistema(&self) -> &Self::S;
    fn sistema_mut(&mut self) -> &mut Self::S;
    /// Põe no disco o que o registro gravou: daqui em diante, nem uma queda
    /// de energia desfaz.
    fn descarregar(&mut self) -> Result<(), String>;
    fn boot(&self) -> Result<IdBoot, String>;
    fn efetivo(&self) -> Result<Efetivo, String>;
    fn maquina(&self) -> Result<Maquina, String>;
    /// Regras do app que uma medição aplicaria agora, como no `meta.json`.
    fn regras(&self) -> Result<Value, String>;
    /// Jogos e anticheats instalados.
    fn levantar(&self) -> Levantamento;
    fn esperar(&mut self, d: Duration) -> Result<(), String>;
    /// Mede este boot: `pasta/<simulador>/livre/<api>/base-N.csv`.
    fn medir_boot(&mut self, pasta: &Path, semente: u64) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Fase {
    Descoberta,
    Confirmacao,
}

impl std::fmt::Display for Fase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Fase::Descoberta => "descoberta",
            Fase::Confirmacao => "confirmação",
        })
    }
}

/// Um boot da agenda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Passo {
    lado: String,
    fase: Fase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Etapa {
    /// O lado do próximo boot ainda não está (todo) no registro.
    AGravar,
    /// Gravado neste boot; vale no próximo.
    Gravado(IdBoot),
    /// Registro de volta ao original neste boot; falta reiniciar e conferir.
    Voltando(IdBoot),
}

/// Um valor do registro antes da campanha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Antes {
    local: Local,
    dword: Option<u32>,
    /// Chaves que não existiam, da mais funda para a raiz.
    ausentes: Vec<String>,
}

impl Antes {
    fn ler<S: Sistema>(s: &S, local: Local) -> Result<Self, String> {
        Ok(Self {
            dword: s.ler_dword(local.raiz, &local.chave, &local.valor)?,
            ausentes: sistema::ausentes(s, local.raiz, &local.chave),
            local,
        })
    }

    fn original(&self) -> OriginalSistema {
        OriginalSistema {
            local: self.local.clone(),
            anterior: Anterior::Dword(self.dword),
            criadas: self.ausentes.clone(),
        }
    }
}

/// O que uma campanha nova mede.
struct Alvo {
    candidatos: Vec<String>,
    /// Só a confirmação, em boots novos, do que esta descoberta mostrou.
    descoberta: Option<Campanha>,
}

impl Alvo {
    fn descobrir(candidatos: Vec<String>) -> Self {
        Self {
            candidatos,
            descoberta: None,
        }
    }

    /// Os candidatos que, na descoberta `id`, perderam do original em alguma
    /// API.
    fn confirmar(raiz: &Path, id: &str) -> Result<Self, String> {
        let d = descoberta(raiz, id)?;
        let m = medidos(raiz, &d)?;
        let candidatos: Vec<String> = (d.candidatos.iter())
            .filter(|nome| {
                apis().iter().any(|api| {
                    let e = m.efeito(FASES[0], (nome, BASE), api);
                    matches!(e, Some(Efeito::Melhora(_)))
                })
            })
            .cloned()
            .collect();
        if candidatos.is_empty() {
            return Err(format!(
                "{id}: o original não foi melhor em nenhuma API: não há o que confirmar"
            ));
        }
        Ok(Self {
            candidatos,
            descoberta: Some(d),
        })
    }

    fn fase(&self) -> Fase {
        if self.descoberta.is_some() {
            Fase::Confirmacao
        } else {
            Fase::Descoberta
        }
    }
}

/// Uma campanha em andamento (`estado.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Campanha {
    /// Carimbo do começo e nome da pasta.
    id: String,
    candidatos: Vec<String>,
    /// Numa campanha só de confirmação, a campanha da descoberta.
    #[serde(default)]
    descoberta: Option<String>,
    semente: u64,
    maquina: Maquina,
    /// Estado efetivo antes da campanha (o do lado `base`).
    original: Efetivo,
    /// Registro de antes da campanha, em todo valor que ela pode gravar.
    valores: Vec<Antes>,
    /// O que está fora do original agora, para o motor desfazer.
    originais: Vec<OriginalSistema>,
    agenda: Vec<Passo>,
    /// Boots da agenda já medidos.
    feitos: usize,
    etapa: Etapa,
    /// Com `--sozinho`: os reinícios que o kit já pediu.
    #[serde(default)]
    sozinho: Option<sozinho::Pedidos>,
    /// Veredito de “sem piora” de cada candidato, calculado quando todos os
    /// boots estão medidos ([`sem_piora`]); vazio antes disso e nas
    /// campanhas arquivadas antes de existir.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sem_piora: BTreeMap<String, SemPiora>,
}

/// Registro de um boot medido (`boot-NN/boot.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct BootMedido {
    lado: String,
    fase: Fase,
    boot: IdBoot,
    efetivo: Efetivo,
}

impl Campanha {
    fn pasta(&self, raiz: &Path) -> PathBuf {
        raiz.join(&self.id)
    }

    fn pasta_boot(&self, raiz: &Path, i: usize) -> PathBuf {
        self.pasta(raiz).join(format!("boot-{:02}", i + 1))
    }

    fn gravar(&self, raiz: &Path) -> Result<(), String> {
        gravar_json(&arquivo(raiz), self)
    }

    /// Os originais no formato do motor.
    fn estado(&self) -> Estado {
        Estado {
            sistema: self.originais.clone(),
            ..Estado::default()
        }
    }

    /// O registro destoa do de antes da campanha onde `originais` não diz?
    /// (Uma queda desfez uma volta já conferida, ou outro programa mexeu.)
    /// Então volta a contar como fora do original, para o motor regravar.
    fn reaver<S: Sistema>(&mut self, s: &S) -> Result<bool, String> {
        let mut achou = false;
        for a in &self.valores {
            let l = &a.local;
            if !self.originais.iter().any(|o| o.local.mesmo(l))
                && s.ler_dword(l.raiz, &l.chave, &l.valor)? != a.dword
            {
                println!(
                    "{} não está como antes da campanha: regravando",
                    l.descricao()
                );
                self.originais.push(a.original());
                achou = true;
            }
        }
        Ok(achou)
    }

    /// O próximo boot; `None` = todos medidos.
    fn passo(&self) -> Option<&Passo> {
        self.agenda.get(self.feitos)
    }

    fn resumo(&self) -> String {
        format!(
            "campanha com reinício {} ({}): {} de {} boots medidos; {}",
            self.id,
            self.candidatos.join(", "),
            self.feitos,
            self.agenda.len(),
            match self.etapa {
                Etapa::Voltando(_) =>
                    "registro de volta ao original, falta reiniciar e conferir com `nvt-medir voltar`",
                _ if self.sozinho.is_some() =>
                    "ela segue sozinha depois de cada reinício; para parar, `nvt-medir voltar`",
                _ => "siga com `nvt-medir reinicio continuar` ou desista com `nvt-medir voltar`",
            }
        )
    }
}

fn raiz_campanhas() -> PathBuf {
    Path::new(PASTA).join("reinicio")
}

fn arquivo(raiz: &Path) -> PathBuf {
    raiz.join("estado.json")
}

fn ler(raiz: &Path) -> Result<Option<Campanha>, String> {
    ler_json(&arquivo(raiz)).map_err(|e| {
        format!(
            "{e} (os originais também estão no voltar.reg da pasta mais nova de {})",
            raiz.display()
        )
    })
}

/// A campanha arquivada `id`, que tem de ser uma descoberta medida até o fim.
fn descoberta(raiz: &Path, id: &str) -> Result<Campanha, String> {
    let arquivo = raiz.join(id).join("campanha.json");
    let c: Campanha = ler_json(&arquivo)?
        .ok_or_else(|| format!("{}: não há essa campanha arquivada", arquivo.display()))?;
    if c.id != id || c.feitos < c.agenda.len() || c.agenda.iter().any(|p| p.fase != FASES[0].0) {
        return Err(format!(
            "{id}: só dá para confirmar uma descoberta medida até o fim e ainda sem confirmação"
        ));
    }
    Ok(c)
}

/// Boots de uma fase: [`BLOCOS`] blocos com a base e cada candidato uma vez,
/// na ordem sorteada nos ímpares e invertida nos pares.
fn agenda(candidatos: &[String], fase: Fase, semente: u64) -> Result<Vec<Passo>, String> {
    let mut lados = vec![BASE];
    for nome in candidatos {
        lados.push(candidato(nome)?.nome);
    }
    let mut sorteio = Sorteio::novo(semente);
    let mut memoria = BTreeMap::new();
    Ok((1..=BLOCOS)
        .flat_map(|b| auto::ordem("", &lados, &mut memoria, &mut sorteio, b))
        .map(|lado| Passo {
            lado: lado.to_owned(),
            fase,
        })
        .collect())
}

/// Os originais num `.reg`: a saída se o kit não rodar.
fn texto_reg(valores: &[Antes]) -> String {
    let mut t = String::from("Windows Registry Editor Version 5.00\r\n");
    for a in valores {
        let dado = (a.dword).map_or_else(|| "-".to_owned(), |v| format!("dword:{v:08x}"));
        t.push_str(&format!(
            "\r\n[HKEY_LOCAL_MACHINE\\{}]\r\n\"{}\"={dado}\r\n",
            a.local.chave, a.local.valor
        ));
    }
    t
}

/// O que a trava de anticheat avisa, sem bloquear, de cada candidato, na
/// ordem em que foram pedidos: `<candidato>: <aviso>`.
fn avisos_da_trava(
    instalados: &Levantamento,
    candidatos: &[String],
) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    for nome in candidatos {
        let c = candidato(nome)?;
        v.extend((instalados.avisos(c.desliga).into_iter()).map(|a| format!("{}: {a}", c.nome)));
    }
    Ok(v)
}

/// Por que este candidato não pode ser medido neste PC; vazio = pode.
fn recusas<S: Sistema>(
    s: &S,
    c: &Candidato,
    original: &Efetivo,
    instalados: &Levantamento,
) -> Result<Vec<String>, String> {
    let mut v = instalados.impedimentos(c.desliga);
    if c.desliga.contains(&Protecao::Hvci) {
        v.extend(vbs_travado(s, original)?);
    }
    if c.esperado(original) == *original {
        v.push("este PC já está assim, ou não tem o recurso: nada a medir".into());
    }
    Ok(v)
}

/// O que um comando deixou.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Andamento {
    /// Um lado gravado, ou o registro de volta: falta reiniciar.
    Reiniciar,
    /// Campanha arquivada no original; com aviso se algo destoa.
    Voltou(Option<String>),
}

/// Confere tudo, guarda os originais e grava o primeiro lado.
fn iniciar_com<P: Pc>(
    pc: &mut P,
    raiz: &Path,
    id: String,
    alvo: &Alvo,
    semente: u64,
) -> Result<Andamento, String> {
    let c = preparar(pc, raiz, id, alvo, semente, None)?;
    seguir(pc, raiz, c).map_err(|e| com_saida(pc, raiz, &e))
}

/// Confere tudo e guarda os originais, sem gravar nada no registro.
fn preparar<P: Pc>(
    pc: &P,
    raiz: &Path,
    id: String,
    alvo: &Alvo,
    semente: u64,
    sozinho: Option<sozinho::Pedidos>,
) -> Result<Campanha, String> {
    let candidatos = &alvo.candidatos;
    if let Some(c) = ler(raiz)? {
        return Err(format!("já há uma {}", c.resumo()));
    }
    if candidatos.is_empty() {
        return Err("diga os candidatos (veja `nvt-medir reinicio plano`)".into());
    }
    if let Some((_, c)) = candidatos
        .iter()
        .enumerate()
        .find(|(i, c)| candidatos[..*i].contains(c))
    {
        return Err(format!("“{c}” repetido"));
    }
    let desliga = desliga(candidatos)?;
    let maquina = pc.maquina()?;
    if maquina.commit.ends_with(auto::MUDANCAS) {
        return Err(
            "crates/ ou regras/ têm mudanças fora do commit, e todos os boots precisam do mesmo código".into(),
        );
    }
    let original = pc.efetivo()?;
    if let Some(d) = &alvo.descoberta {
        conferir_descoberta(pc, raiz, d, &maquina, &original)?;
    }
    let instalados = if desliga.is_empty() {
        Levantamento::default()
    } else {
        pc.levantar()
    };
    // Antes de qualquer gravação (e do reinício, com `--sozinho`), mesmo que
    // um bloqueio recuse a campanha em seguida.
    for a in avisos_da_trava(&instalados, candidatos)? {
        println!("AVISO: {a}");
    }
    let mut valores: Vec<Antes> = Vec::new();
    let mut motivos = Vec::new();
    for nome in candidatos {
        let c = candidato(nome)?;
        for m in recusas(pc.sistema(), c, &original, &instalados)? {
            motivos.push(format!("{nome}: {m}"));
        }
        for (l, _) in c.locais() {
            if !valores.iter().any(|a| a.local.mesmo(&l)) {
                valores.push(Antes::ler(pc.sistema(), l)?);
            }
        }
    }
    if !motivos.is_empty() {
        return Err(motivos.join("\n  "));
    }
    let c = Campanha {
        id,
        candidatos: candidatos.clone(),
        descoberta: alvo.descoberta.as_ref().map(|d| d.id.clone()),
        semente,
        maquina,
        original,
        valores,
        originais: Vec::new(),
        agenda: agenda(candidatos, alvo.fase(), semente)?,
        feitos: 0,
        etapa: Etapa::AGravar,
        sozinho,
        sem_piora: BTreeMap::new(),
    };
    let reg = c.pasta(raiz).join("voltar.reg");
    gravar_bytes(&reg, texto_reg(&c.valores).as_bytes())?;
    c.gravar(raiz)?;
    Ok(c)
}

/// A descoberta foi medida neste PC, no mesmo estado, com a cena e as regras
/// de agora? O commit pode ser outro: o resto do código não muda a medição.
fn conferir_descoberta<P: Pc>(
    pc: &P,
    raiz: &Path,
    d: &Campanha,
    maquina: &Maquina,
    original: &Efetivo,
) -> Result<(), String> {
    let mut mudou = d.maquina.mudancas(&Maquina {
        commit: d.maquina.commit.clone(),
        ..maquina.clone()
    });
    if *original != d.original {
        mudou.push(format!("estado do Windows {} → {original}", d.original));
    }
    let regras = pc.regras()?;
    for s in Simulador::TODOS {
        let agora = json!({"cena": s.cena(), "gpu": d.maquina.gpu, "regras": regras});
        let igual = (0..d.feitos).all(|i| {
            relatorio::ler_meta(&d.pasta_boot(raiz, i).join(s.nome()))
                .is_some_and(|antes| auto::comparavel(&agora, &antes))
        });
        if !igual {
            mudou.push(format!("cena do {} ou regras do app", s.nome()));
        }
    }
    if mudou.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "a descoberta {} não vale para confirmar agora, porque mudou: {}",
            d.id,
            mudou.join("; ")
        ))
    }
}

/// Proteções ligadas antes da campanha e desligadas neste boot.
fn desligadas(antes: &Efetivo, agora: &Efetivo) -> Vec<&'static str> {
    [
        ("VBS", antes.vbs, agora.vbs),
        ("integridade de memória (HVCI)", antes.hvci, agora.hvci),
        (
            "mitigação do Spectre v2",
            antes.spectre_v2,
            agora.spectre_v2,
        ),
        ("mitigação do Meltdown", antes.kva_shadow, agora.kva_shadow),
    ]
    .into_iter()
    .filter_map(|(nome, antes, agora)| (antes && !agora).then_some(nome))
    .collect()
}

/// O erro, como o PC fica e a saída: quem para no meio não pode achar que
/// está tudo como antes.
fn com_saida<P: Pc>(pc: &P, raiz: &Path, erro: &str) -> String {
    let Ok(Some(c)) = ler(raiz) else {
        return erro.to_owned();
    };
    let agora = pc.efetivo();
    let desligadas = (agora.as_ref()).map_or_else(|_| Vec::new(), |e| desligadas(&c.original, e));
    let registro_igual = c.valores.iter().all(|a| {
        let l = &a.local;
        pc.sistema().ler_dword(l.raiz, &l.chave, &l.valor) == Ok(a.dword)
    });
    let saida = if !desligadas.is_empty() {
        format!(
            "ATENÇÃO: a proteção segue desligada neste PC ({}). Para ligar de volta, rode `nvt-medir voltar` e reinicie",
            desligadas.join(", ")
        )
    } else if !registro_igual || agora != Ok(c.original) {
        "o PC não está como antes da campanha. Para desistir, rode `nvt-medir voltar` e reinicie"
            .to_owned()
    } else {
        "o PC está como antes da campanha. Para desistir, rode `nvt-medir voltar`".to_owned()
    };
    format!("{erro}\n{saida}")
}

/// Grava o lado do próximo boot ou, com todos medidos, escreve o relatório e
/// volta ao original.
fn seguir<P: Pc>(pc: &mut P, raiz: &Path, mut c: Campanha) -> Result<Andamento, String> {
    let Some(lado) = c.passo().map(|p| p.lado.clone()) else {
        let m = medidos(raiz, &c)?;
        // Guardado na campanha arquivada, junto do relatório.
        c.sem_piora = (c.candidatos.iter())
            .map(|nome| (nome.clone(), sem_piora(&m, nome)))
            .collect();
        let t = texto(&c, &m)?;
        let destino = c.pasta(raiz).join("relatorio.txt");
        std::fs::write(&destino, &t).map_err(|e| format!("{}: {e}", destino.display()))?;
        println!("{t}");
        return desfazer(pc, raiz, c);
    };
    let boot = pc.boot()?;
    let quer = pedido(&lado)?;
    c.reaver(pc.sistema())?;
    let s = pc.sistema_mut();
    let mut ajustes = Vec::new();
    for (local, para) in &quer {
        let de = s.ler_dword(local.raiz, &local.chave, &local.valor)?;
        if de != Some(*para) {
            ajustes.push(AjusteSistema {
                setting: lado.clone(),
                local: local.clone(),
                de,
                para: *para,
            });
        }
    }
    let reverter: Vec<OriginalSistema> = c
        .originais
        .iter()
        .filter(|o| !quer.iter().any(|(l, _)| l.mesmo(&o.local)))
        .cloned()
        .collect();
    // O motor guarda os originais no disco antes da primeira gravação. Uma
    // falha daqui em diante deixa a campanha em `AGravar`, e `continuar`
    // tenta de novo.
    let r = sistema::aplicar(s, &mut c.estado(), &ajustes, &reverter, |e| {
        c.originais.clone_from(&e.sistema);
        c.gravar(raiz)
    })?;
    if !r.falhas.is_empty() {
        return Err(format!("não gravou tudo: {}", r.falhas.join("; ")));
    }
    pc.descarregar()?;
    c.etapa = Etapa::Gravado(boot);
    c.gravar(raiz)?;
    Ok(Andamento::Reiniciar)
}

/// A mesma máquina, e a trava de anticheat para a campanha inteira.
fn conferir_campanha<P: Pc>(pc: &P, c: &Campanha) -> Result<(), String> {
    let mudou = c.maquina.mudancas(&pc.maquina()?);
    if !mudou.is_empty() {
        return Err(format!(
            "o PC mudou desde o começo da campanha e os boots não se comparam mais: {}",
            mudou.join("; ")
        ));
    }
    let desliga = desliga(&c.candidatos)?;
    if desliga.is_empty() {
        return Ok(());
    }
    let motivos = pc.levantar().impedimentos(&desliga);
    if motivos.is_empty() {
        Ok(())
    } else {
        Err(motivos.join("\n  "))
    }
}

/// O registro e o estado efetivo deste boot são os do lado?
fn conferir_lado<P: Pc>(pc: &P, c: &Campanha, lado: &str) -> Result<Efetivo, String> {
    let quer = pedido(lado)?;
    for Antes {
        local: l, dword: d, ..
    } in &c.valores
    {
        let certo = quer
            .iter()
            .find(|(x, _)| x.mesmo(l))
            .map_or(*d, |(_, v)| Some(*v));
        let atual = pc.sistema().ler_dword(l.raiz, &l.chave, &l.valor)?;
        if atual != certo {
            return Err(format!(
                "{} mudou fora do kit: está {}, e o lado {lado} pede {}",
                l.descricao(),
                dword(atual),
                dword(certo)
            ));
        }
    }
    let certo = do_lado(lado)?.map_or(c.original, |x| x.esperado(&c.original));
    let agora = pc.efetivo()?;
    if agora != certo {
        return Err(format!(
            "o lado {lado} não pegou neste boot (trava de UEFI, política ou outro programa)\n  esperado: {certo}\n  agora:    {agora}"
        ));
    }
    Ok(agora)
}

fn dword(v: Option<u32>) -> String {
    v.map_or_else(|| "ausente".to_owned(), |v| v.to_string())
}

/// Quanto falta esperar para medir, com o PC ligado há `ligado_ms`.
fn espera(ligado_ms: u64) -> Result<Duration, String> {
    let s = ligado_ms / 1000;
    if s > LIMITE_S {
        return Err(format!(
            "o PC está ligado há {} min, e a medição tem de começar em até {} min: reinicie de novo (Reiniciar, não Desligar)",
            s / 60,
            LIMITE_S / 60
        ));
    }
    Ok(Duration::from_millis(
        (ESPERA_S * 1000).saturating_sub(ligado_ms),
    ))
}

/// Depois de um reinício: confere e mede o boot, e segue para o próximo.
fn continuar_com<P: Pc>(pc: &mut P, raiz: &Path) -> Result<Andamento, String> {
    proximo(pc, raiz).map_err(|e| com_saida(pc, raiz, &e))
}

fn proximo<P: Pc>(pc: &mut P, raiz: &Path) -> Result<Andamento, String> {
    let mut c = ler(raiz)?.ok_or("nenhuma campanha em andamento")?;
    match c.etapa {
        Etapa::Voltando(_) => return desfazer(pc, raiz, c),
        Etapa::AGravar => {}
        Etapa::Gravado(antes) => medir_passo(pc, raiz, &mut c, &antes)?,
    }
    // De novo antes de gravar: a medição levou minutos, ou nem rodou agora.
    if c.passo().is_some() {
        conferir_campanha(pc, &c)?;
    }
    seguir(pc, raiz, c)
}

/// Mede o boot da vez e o conta. No fim da descoberta, agenda a confirmação
/// de quem ainda pode ser promovido.
fn medir_passo<P: Pc>(
    pc: &mut P,
    raiz: &Path,
    c: &mut Campanha,
    antes: &IdBoot,
) -> Result<(), String> {
    let passo = c.passo().ok_or("a campanha já mediu todos os boots")?;
    let Passo { lado, fase } = passo.clone();
    let pasta = c.pasta_boot(raiz, c.feitos);
    let registro = pasta.join("boot.json");
    // Com `boot.json`, o boot foi medido e a interrupção veio antes de contar.
    if ler_json::<BootMedido>(&registro)?.is_none() {
        let boot = pc.boot()?;
        if !boot.depois_de(antes) {
            return Err(
                "este ainda é o boot em que o lado foi gravado: reinicie o PC antes (Reiniciar, não Desligar)".into(),
            );
        }
        conferir_campanha(pc, c)?;
        let efetivo = conferir_lado(pc, c, &lado)?;
        println!(
            "boot {} de {} ({fase}): {lado}\n  {efetivo}",
            c.feitos + 1,
            c.agenda.len()
        );
        pc.esperar(espera(boot.ligado_ms)?)?;
        descartar(&pasta)?;
        pc.medir_boot(&pasta, c.semente)?;
        let medido = BootMedido {
            lado,
            fase,
            boot,
            efetivo,
        };
        gravar_json(&registro, &medido)?;
    }
    c.feitos += 1;
    c.etapa = Etapa::AGravar;
    if c.passo().is_none() && fase == Fase::Descoberta {
        let m = medidos(raiz, c)?;
        let melhores: Vec<String> = c
            .candidatos
            .iter()
            .filter(|l| pode_promover(&m, l))
            .cloned()
            .collect();
        if melhores.is_empty() {
            println!("nenhum candidato melhorou sem piora: não há o que confirmar");
        } else {
            println!("confirmação, com boots novos: {}", melhores.join(", "));
            let semente = c.semente.wrapping_add(1);
            c.agenda
                .extend(agenda(&melhores, Fase::Confirmacao, semente)?);
        }
    }
    c.gravar(raiz)
}

/// Guarda de lado a medição interrompida de um boot.
fn descartar(pasta: &Path) -> Result<(), String> {
    if !pasta.exists() {
        return Ok(());
    }
    let destino = (1..)
        .map(|i| pasta.with_extension(format!("descartado-{i}")))
        .find(|p| !p.exists())
        .expect("sempre há um número livre");
    std::fs::rename(pasta, &destino).map_err(|e| format!("{}: {e}", pasta.display()))
}

/// Volta ao original em qualquer ponto; `None` = não havia campanha.
fn voltar_com<P: Pc>(pc: &mut P, raiz: &Path) -> Result<Option<Andamento>, String> {
    match ler(raiz)? {
        Some(c) => desfazer(pc, raiz, c).map(Some),
        None => Ok(None),
    }
}

/// Registro de volta ao original e, se o estado deste boot já é o de antes,
/// campanha arquivada; senão, falta um reinício. Desfaz antes de conferir
/// qualquer coisa: nem a trava nem a identidade do PC seguram a volta.
///
/// Só arquiva com todo valor igual ao de antes, relido e já no disco.
fn desfazer<P: Pc>(pc: &mut P, raiz: &Path, mut c: Campanha) -> Result<Andamento, String> {
    let regravou = c.reaver(pc.sistema())?;
    let r = sistema::desfazer(pc.sistema_mut(), &mut c.estado(), |e| {
        c.originais.clone_from(&e.sistema);
        c.gravar(raiz)
    })?;
    if !r.falhas.is_empty() {
        return Err(format!(
            "não voltou tudo: {} (rode como administrador, ou importe {})",
            r.falhas.join("; "),
            c.pasta(raiz).join("voltar.reg").display()
        ));
    }
    pc.descarregar()?;
    let boot = pc.boot()?;
    let efetivo = pc.efetivo();
    let mut aviso = None;
    if efetivo != Ok(c.original) {
        match c.etapa {
            // Reiniciou com o registro já certo, e mesmo assim não é o de antes.
            Etapa::Voltando(antes) if !regravou && boot.depois_de(&antes) => {
                aviso = Some(format!(
                    "o registro voltou, mas o estado deste boot não é o de antes da campanha\n  antes: {}\n  agora: {}",
                    c.original,
                    efetivo.map_or_else(|e| format!("não lido ({e})"), |e| e.to_string())
                ));
            }
            _ => {
                c.etapa = Etapa::Voltando(boot);
                c.gravar(raiz)?;
                return Ok(Andamento::Reiniciar);
            }
        }
    }
    gravar_json(&c.pasta(raiz).join("campanha.json"), &c)?;
    apagar_json(&arquivo(raiz))?;
    Ok(Andamento::Voltou(aviso))
}

// ── Leitura e veredito ──────────────────────────────────────────────────────

/// Boots medidos, um por unidade, por (fase, lado, API).
struct Medidos(BTreeMap<(Fase, String, &'static str), Vec<Sessao>>);

impl Medidos {
    fn unidades(&self, fase: Fase, lado: &str, api: &'static str) -> &[Sessao] {
        self.0
            .get(&(fase, lado.to_owned(), api))
            .map_or(&[], Vec::as_slice)
    }

    /// Efeito numa fase do segundo lado do `par` contra o primeiro; `None` =
    /// ele não foi medido nela.
    fn efeito(&self, (fase, alfa): (Fase, f64), par: (&str, &str), api: &Api) -> Option<Efeito> {
        let (base, cand) = self.par(fase, par, api);
        (!cand.is_empty()).then(|| relatorio::efeito_mascarado(base, cand, alfa, &api.fora))
    }

    fn par(&self, fase: Fase, (de, para): (&str, &str), api: &Api) -> (&[Sessao], &[Sessao]) {
        (
            self.unidades(fase, de, api.nome),
            self.unidades(fase, para, api.nome),
        )
    }
}

/// Uma API do veredito.
struct Api {
    sim: Simulador,
    nome: &'static str,
    /// Grupos que não decidem nela.
    fora: Vec<Grupo>,
}

fn apis() -> Vec<Api> {
    Simulador::TODOS
        .into_iter()
        .flat_map(|sim| {
            sim.apis_decisivas().iter().map(move |nome| Api {
                sim,
                nome,
                fora: sim.fora(nome),
            })
        })
        .collect()
}

/// As sessões de um boot numa unidade só: a mediana de cada métrica.
fn unidade(lado: &str, sessoes: &[Sessao]) -> Option<Sessao> {
    let primeira = sessoes.first()?;
    let m = |f: fn(&Sessao) -> f64| mediana(sessoes.iter().map(f).collect());
    let o = |f: fn(&Sessao) -> Option<f64>| {
        let v: Vec<f64> = sessoes.iter().filter_map(f).collect();
        (!v.is_empty()).then(|| mediana(v))
    };
    Some(Sessao {
        rotulo: lado.to_owned(),
        frames: sessoes.iter().map(|s| s.frames).sum(),
        oscilacao: m(|s| s.oscilacao),
        fps_medio: m(|s| s.fps_medio),
        low_1: m(|s| s.low_1),
        ft_p99: m(|s| s.ft_p99),
        tela_media: o(|s| s.tela_media),
        tela_p99: o(|s| s.tela_p99),
        entrada_tela_media: o(|s| s.entrada_tela_media),
        entrada_tela_p99: o(|s| s.entrada_tela_p99),
        entrada_media: o(|s| s.entrada_media),
        entrada_p99: o(|s| s.entrada_p99),
        inicio_ms: o(|s| s.inicio_ms),
        modo: primeira.modo.clone(),
    })
}

/// Lê do disco os boots já contados e, numa campanha só de confirmação, os da
/// descoberta dela.
fn medidos(raiz: &Path, c: &Campanha) -> Result<Medidos, String> {
    let mut m = match &c.descoberta {
        Some(id) => medidos(raiz, &descoberta(raiz, id)?)?.0,
        None => BTreeMap::new(),
    };
    for (i, p) in c.agenda.iter().take(c.feitos).enumerate() {
        let pasta = c.pasta_boot(raiz, i);
        let boot: BootMedido = ler_json(&pasta.join("boot.json"))?
            .ok_or_else(|| format!("{}: sem boot.json", pasta.display()))?;
        if (&boot.lado, boot.fase) != (&p.lado, p.fase) {
            return Err(format!("{}: não é o boot da agenda", pasta.display()));
        }
        for api in apis() {
            let dir = pasta.join(api.sim.nome()).join("livre").join(api.nome);
            let u = relatorio::sessoes(&dir)?
                .get(BASE)
                .and_then(|s| unidade(&p.lado, s))
                .ok_or_else(|| format!("{}: sem sessão válida", dir.display()))?;
            m.entry((p.fase, p.lado.clone(), api.nome))
                .or_insert_with(Vec::new)
                .push(u);
        }
    }
    Ok(Medidos(m))
}

/// Se a confirmação repetir a descoberta, o candidato é promovido?
fn pode_promover(m: &Medidos, lado: &str) -> bool {
    let efeitos: Vec<Efeito> = apis()
        .iter()
        .filter_map(|api| m.efeito(FASES[0], (BASE, lado), api))
        .collect();
    relatorio::decisao(&efeitos) == Decisao::Promover
}

/// Quanto a base variou entre boots, por métrica: (maior − menor) sobre a
/// mediana.
fn variacao(base: &[Sessao]) -> String {
    METRICAS
        .iter()
        .filter(|(_, _, _, g)| *g != Grupo::Informativa)
        .filter_map(|(nome, f, _, _)| {
            let v: Vec<f64> = base.iter().filter_map(f).collect();
            let menor = v.iter().copied().reduce(f64::min)?;
            let maior = v.iter().copied().reduce(f64::max)?;
            Some(format!(
                "{nome} {:.1} %",
                (maior - menor) / mediana(v) * 100.0
            ))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// As comparações do `par` numa API, por fase medida.
fn comparacoes(m: &Medidos, par: (&str, &str), api: &Api) -> String {
    let mut t = String::new();
    for (fase, alfa) in FASES {
        let (base, cand) = m.par(fase, par, api);
        if cand.is_empty() {
            continue;
        }
        t.push_str(&format!(
            "  {fase} ({} × {} boots)\n",
            base.len(),
            cand.len()
        ));
        for l in relatorio::comparacao(base, cand, alfa, GANHO_MINIMO) {
            t.push_str(&format!("  {l}\n"));
        }
    }
    t
}

fn pior(e: &Efeito) -> bool {
    matches!(e, Efeito::Piora(_) | Efeito::Misto(_))
}

/// As fases medidas do `par` numa API, para dizer o que piorou.
fn fases<'a>(m: &'a Medidos, par: (&str, &str), api: &Api) -> Fases<'a> {
    let confirmacao = m.par(Fase::Confirmacao, par, api);
    Fases {
        descoberta: m.par(Fase::Descoberta, par, api),
        confirmacao: (!confirmacao.1.is_empty()).then_some(confirmacao),
        rodada: None,
        rodada_confirmacao: None,
    }
}

/// Veredito de “sem piora” de um candidato contra a base: a regra de piora de
/// sempre ([`pior`]: `Piora` ou `Misto`), API por API, sobre os boots da
/// descoberta e, se houve, os da confirmação. A piora de qualquer fase conta,
/// tenha a outra repetido ou não. Não pede confirmação: o candidato que
/// ninguém confirmou vale pela descoberta. Boots a menos que o mínimo, em
/// qualquer API, deixam o veredito indeterminado. Não muda a decisão.
fn sem_piora(m: &Medidos, nome: &str) -> SemPiora {
    let par = (BASE, nome);
    let estratos: Vec<EfeitoDeEstrato> = apis()
        .iter()
        .map(|api| {
            let [descoberta, confirmacao] = FASES.map(|f| m.efeito(f, par, api));
            let descoberta = descoberta.unwrap_or(Efeito::Insuficiente);
            let efeito = [Some(descoberta), confirmacao]
                .into_iter()
                .flatten()
                .find(pior)
                .unwrap_or(descoberta);
            let pioras = if pior(&efeito) {
                relatorio::pioras(&fases(m, par, api), &api.fora)
            } else {
                Vec::new()
            };
            EfeitoDeEstrato {
                estrato: api.nome.to_owned(),
                efeito,
                pioras,
            }
        })
        .collect();
    relatorio::sem_piora(&estratos, &[], "boots")
}

/// Relatório de um candidato: a decisão, o veredito de “sem piora” e as
/// comparações por API e fase.
fn texto_candidato(m: &Medidos, nome: &str) -> String {
    let mut efeitos = Vec::new();
    let mut t = String::new();
    for api in apis() {
        let par = (BASE, nome);
        let [descoberta, confirmacao] = FASES.map(|f| m.efeito(f, par, &api));
        let efeito =
            relatorio::efeito_confirmado(descoberta.unwrap_or(Efeito::Insuficiente), confirmacao);
        efeitos.push(efeito);
        t.push_str(&format!(" {}: {efeito}\n", api.nome));
        t.push_str(&comparacoes(m, par, &api));
        // A régua confirma a API que melhorou; o resto só informa.
        if let Some(e) = confirmacao.filter(|e| pior(e) && !pior(&efeito)) {
            t.push_str(&format!("  atenção: {e} só na confirmação\n"));
        }
        let (base, cand) = m.par(Fase::Descoberta, par, &api);
        if let Some(g) = relatorio::limitrofe(base, cand, &api.fora) {
            t.push_str(&format!(
                "  tendência de 1–2 % ({}): a campanha não tem rodada limítrofe\n",
                g.chave()
            ));
        }
    }
    let decisao = relatorio::texto_decisao(relatorio::decisao(&efeitos), None);
    format!("\n{nome}: {decisao}\n {}\n{t}", sem_piora(m, nome).linha())
}

/// O que os boots novos dizem, numa API, do que a descoberta mostrou: o texto
/// e o efeito que conta para a decisão. A melhora tem de repetir no mesmo
/// grupo, qualquer que seja o outro que também melhore, e quem diz se há
/// piora são os boots novos.
fn confirmou(m: &Medidos, par: (&str, &str), api: &Api) -> (String, Efeito) {
    let [antes, agora] = FASES.map(|f| (m.efeito(f, par, api)).unwrap_or(Efeito::Insuficiente));
    let repetidas = match antes {
        Efeito::Melhora(g) => {
            let p = m.par(Fase::Confirmacao, par, api);
            relatorio::melhoras_no_grupo(p, ALFA_CONFIRMA, GANHO_MINIMO, g, &api.fora)
        }
        _ => Vec::new(),
    };
    if pior(&agora) {
        let t = if agora == antes {
            format!("CONFIRMOU: {antes}, de novo")
        } else {
            format!("{agora} na confirmação (na descoberta: {antes})")
        };
        (t, agora)
    } else if !repetidas.is_empty() {
        let v: Vec<String> = (repetidas.iter())
            .map(|(metrica, d, _)| format!("{metrica} {d:+.2}%"))
            .collect();
        (
            format!("CONFIRMOU: {antes}, de novo em {}", v.join(" · ")),
            antes,
        )
    } else if matches!(antes, Efeito::Melhora(_)) || pior(&antes) {
        let t = format!("NÃO CONFIRMOU: {antes} só na descoberta (na confirmação: {agora})");
        (t, Efeito::Neutro)
    } else {
        let t = format!("nada a confirmar ({antes} na descoberta; {agora} na confirmação)");
        (t, Efeito::Neutro)
    }
}

/// Relatório de uma campanha só de confirmação, no sentido “original contra
/// candidato”.
fn texto_confirmacao(c: &Campanha, m: &Medidos, nome: &str) -> Result<String, String> {
    let par = (nome, BASE);
    let mut efeitos = Vec::new();
    let mut t = String::new();
    for api in apis() {
        let (texto, efeito) = confirmou(m, par, &api);
        efeitos.push(efeito);
        t.push_str(&format!(" {}: {texto}\n", api.nome));
        t.push_str(&comparacoes(m, par, &api));
    }
    // Só o que difere entre os dois, nas palavras do [`Efetivo`].
    let (original, outro) = (
        c.original.to_string(),
        candidato(nome)?.esperado(&c.original).to_string(),
    );
    let (de, para): (Vec<&str>, Vec<&str>) = (original.split(" · "))
        .zip(outro.split(" · "))
        .filter(|(a, b)| a != b)
        .unzip();
    let decisao = relatorio::texto_decisao(relatorio::decisao(&efeitos), None);
    // O veredito é do candidato contra o original, ao contrário das linhas
    // da confirmação, que leem o original contra o candidato.
    Ok(format!(
        "\n{} contra {} (o original contra o {nome}): {decisao}\n {} — o {nome} contra o original\n{t}",
        de.join(" · "),
        para.join(" · "),
        sem_piora(m, nome).linha()
    ))
}

fn texto(c: &Campanha, m: &Medidos) -> Result<String, String> {
    let maq = &c.maquina;
    let mut t = format!(
        "campanha com reinício {} · Windows {} · {} · driver {} · tela {} · commit {} · semente {}\n\
         original: {}\n\
         unidade: um boot (mediana de {SESSOES_BOOT} sessões por API); {} boots\n",
        c.id,
        maq.windows,
        maq.gpu,
        maq.driver,
        maq.tela,
        maq.commit,
        c.semente,
        c.original,
        c.feitos
    );
    if let Some(d) = &c.descoberta {
        t.push_str(&format!(
            "só a confirmação, em boots novos, da descoberta {d}\n"
        ));
    }
    for api in apis() {
        let base: Vec<Sessao> = FASES
            .iter()
            .flat_map(|(f, _)| m.unidades(*f, BASE, api.nome).to_vec())
            .collect();
        t.push_str(&format!(
            "variação da base em {} boots ({}): {}\n",
            base.len(),
            api.nome,
            variacao(&base)
        ));
    }
    for nome in &c.candidatos {
        t.push_str(&match c.descoberta {
            Some(_) => texto_confirmacao(c, m, nome)?,
            None => texto_candidato(m, nome),
        });
    }
    t.push_str("\nnada foi gravado em regras/: promover é um passo à parte\n");
    Ok(t)
}

// ── O PC de verdade e os comandos ───────────────────────────────────────────

struct PcReal(SistemaReal);

impl PcReal {
    fn novo() -> Self {
        Self(SistemaReal::new(true))
    }
}

impl Pc for PcReal {
    type S = SistemaReal;

    fn sistema(&self) -> &SistemaReal {
        &self.0
    }

    fn sistema_mut(&mut self) -> &mut SistemaReal {
        &mut self.0
    }

    fn descarregar(&mut self) -> Result<(), String> {
        use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE};
        // Todo valor da campanha fica nesta colmeia.
        winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags("SYSTEM", KEY_QUERY_VALUE)
            .and_then(|k| descarregar_colmeia(&k))
            .map_err(|e| {
                format!("o registro foi gravado, mas não deu para pôr no disco: {e}; rode de novo")
            })
    }

    fn boot(&self) -> Result<IdBoot, String> {
        IdBoot::ler(&self.0)
    }

    fn efetivo(&self) -> Result<Efetivo, String> {
        Efetivo::ler()
    }

    fn maquina(&self) -> Result<Maquina, String> {
        const VERSAO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let build = self
            .0
            .ler_texto(Raiz::Hklm, VERSAO, "CurrentBuildNumber")?
            .ok_or("versão do Windows ausente no registro")?;
        let ubr = self.0.ler_dword(Raiz::Hklm, VERSAO, "UBR")?.unwrap_or(0);
        let (driver, gpu) = auto::driver_e_gpu();
        let commit = auto::commit_da_arvore();
        for (nome, v) in [
            ("driver NVIDIA", &driver),
            ("GPU", &gpu),
            ("commit", &commit),
        ] {
            if v.is_empty() {
                return Err(format!("{nome} não lido"));
            }
        }
        let t = nvt_ambiente::tela().map_err(|e| format!("tela: {e}"))?;
        Ok(Maquina {
            windows: format!("{build}.{ubr}"),
            gpu,
            driver,
            tela: format!("{}×{} a {} Hz", t.largura, t.altura, t.hz),
            commit,
        })
    }

    fn regras(&self) -> Result<Value, String> {
        Ok(ambiente::regras_atuais()?.unwrap_or_default())
    }

    fn levantar(&self) -> Levantamento {
        nvt_ambiente::levantar()
    }

    fn esperar(&mut self, d: Duration) -> Result<(), String> {
        if d.is_zero() {
            return interrupcao::conferir();
        }
        println!(
            "começa em {} s (o Windows ainda assenta); não use o PC até o fim",
            d.as_secs()
        );
        let _acordado = Vigilia::iniciar();
        let inicio = Instant::now();
        while inicio.elapsed() < d {
            interrupcao::conferir()?;
            std::thread::sleep(Duration::from_millis(500));
        }
        interrupcao::conferir()
    }

    fn medir_boot(&mut self, pasta: &Path, semente: u64) -> Result<(), String> {
        // Uma queda no meio da medição deixa as regras da base aplicadas.
        ambiente::desfazer()?;
        for s in Simulador::TODOS {
            auto::medir_boot(s, &pasta.join(s.nome()), semente, SESSOES_BOOT)?;
        }
        Ok(())
    }
}

/// Escreve no disco, agora, o que a colmeia da chave tem só na memória.
fn descarregar_colmeia(k: &winreg::RegKey) -> std::io::Result<()> {
    // SAFETY: `k` está emprestada, então o handle fica aberto até o fim da
    // chamada, que não guarda nada dele.
    let r = unsafe { RegFlushKey(k.raw_handle()) };
    match r {
        0 => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e as i32)),
    }
}

/// Abre para escrita, sem gravar, uma chave que a campanha usa.
fn conferir_administrador() -> Result<(), String> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_SET_VALUE};
    winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(VIDEO, KEY_SET_VALUE)
        .map(|_| ())
        .map_err(|_| "rode num terminal de administrador".into())
}

/// Minutos estimados de um boot medido, com a espera e sem o reinício.
fn minutos_por_boot() -> f64 {
    let medir: f64 = Simulador::TODOS
        .into_iter()
        .map(|s| auto::segundos_do_boot(s, SESSOES_BOOT))
        .sum();
    (ESPERA_S as f64 + medir) / 60.0
}

/// Candidatos pedidos (o que não é opção nem o valor dela).
fn pedidos(args: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--semente" {
            it.next();
        } else if !a.starts_with("--") {
            v.push(a.clone());
        }
    }
    v
}

fn tem_sozinho(args: &[String]) -> bool {
    args.iter().any(|a| a == "--sozinho")
}

/// `nvt-medir reinicio plano|iniciar|confirmar|continuar`.
pub fn comando(args: &[String]) -> Result<(), String> {
    let resto = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("plano") => plano(&pedidos(resto)),
        Some("iniciar") => iniciar(resto, |_, nomes| Ok(Alvo::descobrir(nomes))),
        Some("confirmar") => iniciar(resto, |raiz, nomes| match nomes.as_slice() {
            [id] => Alvo::confirmar(raiz, id),
            _ => Err(format!(
                "diga a campanha da descoberta: o nome da pasta dela em {}",
                raiz.display()
            )),
        }),
        Some("continuar") if tem_sozinho(resto) => sozinho::continuar(),
        Some("continuar") => continuar(),
        _ => Err(
            "uso: nvt-medir reinicio plano [candidatos…] | iniciar <candidatos…> [--semente N] [--sozinho] | confirmar <campanha> [--semente N] [--sozinho] | continuar"
                .into(),
        ),
    }
}

/// Só lê.
fn plano(pedidos: &[String]) -> Result<(), String> {
    for p in pedidos {
        candidato(p)?;
    }
    let pc = PcReal::novo();
    if let Some(r) = resumo()? {
        println!("{r}\n");
    }
    let original = pc.efetivo()?;
    println!("neste boot: {original}");
    match recursos_de_hipervisor() {
        Ok(v) if v.is_empty() => println!("Hyper-V, WSL e parecidos: nenhum ligado"),
        Ok(v) => println!(
            "usam o hipervisor e estão ligados: {} (confira se seguem funcionando com a VBS desligada)",
            v.join(", ")
        ),
        Err(e) => println!("Hyper-V, WSL e parecidos: não lidos ({e})"),
    }
    let instalados = pc.levantar();
    println!("jogos conferidos: {}", instalados.jogos.len());
    for a in &instalados.achados {
        println!("anticheat: {} ({})", a.anticheat, a.onde);
    }
    let mut livres = 0;
    for c in CANDIDATOS
        .iter()
        .filter(|c| pedidos.is_empty() || pedidos.iter().any(|p| p == c.nome))
    {
        println!("\n{}: {}\n  fonte: {}", c.nome, c.descricao, c.fonte);
        for (l, para) in c.locais() {
            let atual = pc.sistema().ler_dword(l.raiz, &l.chave, &l.valor)?;
            println!("  {}: {} → {para}", l.descricao(), dword(atual));
        }
        let motivos = recusas(pc.sistema(), c, &original, &instalados)?;
        if motivos.is_empty() {
            livres += 1;
            println!("  pode ser medido");
        }
        for m in motivos {
            println!("  FORA: {m}");
        }
        for a in instalados.avisos(c.desliga) {
            println!("  AVISO: {a}");
        }
    }
    if livres > 0 {
        let blocos = BLOCOS as usize;
        let boots = (livres + 1) * blocos;
        let confirmacao = match 2 * blocos {
            um if um == boots => um.to_string(),
            um => format!("{um} a {boots}"),
        };
        let min = minutos_por_boot();
        println!(
            "\n{livres} candidato(s): {boots} boots na descoberta; se algum melhorar, {confirmacao} na confirmação; e 1 reinício para voltar\n\
             ~{min:.0} min por boot, mais o reinício: ~{:.0} min na descoberta, sem usar o PC enquanto mede\n\
             antes: pause o Windows Update e não mexa no repositório até o fim (a campanha para se algo mudar)\n\
             com `iniciar … --sozinho`, o kit reinicia e continua sozinho até o fim: você só entra no Windows a cada reinício\n\
             sem ele, nada reinicia sozinho; para desistir em qualquer ponto: `nvt-medir voltar` e reiniciar\n\
             se o kit não rodar: importe o voltar.reg da pasta da campanha (serve no modo de segurança) e reinicie",
            min * boots as f64
        );
    }
    Ok(())
}

/// `iniciar` e `confirmar`: o `alvo` sai da raiz das campanhas e dos nomes
/// pedidos.
fn iniciar(
    args: &[String],
    alvo: impl FnOnce(&Path, Vec<String>) -> Result<Alvo, String>,
) -> Result<(), String> {
    let sozinho = tem_sozinho(args);
    if sozinho {
        interrupcao::instalar();
    }
    conferir_administrador()?;
    conferir_frametune()?;
    auto::conferir_nada_ligado()?;
    if let Some(p) = nvt_ambiente::pendente(&pasta_ambiente())? {
        return Err(format!("ambiente: {p}: rode `nvt-medir voltar` antes"));
    }
    crate::presentmon()?;
    let semente = match opcao(args, "--semente") {
        Some(v) => v
            .parse()
            .map_err(|_| "--semente precisa ser um número inteiro")?,
        None => SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_secs()),
    };
    // Os dois simuladores compilados antes do primeiro reinício.
    for s in Simulador::TODOS {
        s.compilar()?;
    }
    let raiz = raiz_campanhas();
    let _vez = vez::pegar(&raiz)?;
    vez::limpar(&raiz);
    let (id, alvo) = (auto::carimbo(), alvo(&raiz, pedidos(args))?);
    let mut pc = PcReal::novo();
    if sozinho {
        return sozinho::iniciar(&mut pc, &raiz, id, &alvo, semente);
    }
    let a = iniciar_com(&mut pc, &raiz, id, &alvo, semente)?;
    anunciar(&raiz, &a)
}

fn continuar() -> Result<(), String> {
    interrupcao::instalar();
    conferir_administrador()?;
    let raiz = raiz_campanhas();
    let _vez = vez::pegar(&raiz)?;
    vez::limpar(&raiz);
    if let Some(c) = ler(&raiz)?.filter(|c| c.sozinho.is_some()) {
        return Err(c.resumo());
    }
    vez::vigiar(&raiz);
    let a = continuar_com(&mut PcReal::novo(), &raiz)?;
    anunciar(&raiz, &a)
}

/// Antes de um `nvt-medir voltar`: se uma campanha estiver rodando em outra
/// janela, pede que pare e espera, para as duas não gravarem juntas.
pub fn assumir() -> Result<Option<vez::Vez>, String> {
    let raiz = raiz_campanhas();
    if raiz.is_dir() {
        vez::assumir(&raiz, Duration::from_secs(5 * 60)).map(Some)
    } else {
        Ok(None)
    }
}

/// Parte da campanha no `nvt-medir voltar`, com a tarefa do `--sozinho`;
/// falso = não havia nada.
pub fn voltar() -> Result<bool, String> {
    let raiz = raiz_campanhas();
    let sozinho::Volta { campanha, tarefa } = sozinho::voltar_com(&mut PcReal::novo(), &raiz);
    if tarefa == Ok(true) {
        println!("a tarefa de logon saiu: nada mais reinicia sozinho");
    }
    let campanha = match campanha {
        Ok(Some(a)) => anunciar(&raiz, &a).map(|()| true),
        Ok(None) => Ok(false),
        Err(e) => Err(e),
    };
    match (campanha, tarefa) {
        (Err(a), Err(b)) => Err(format!("{a}\n{b}")),
        (a, b) => Ok(a? | b?),
    }
}

/// A campanha em andamento numa linha.
pub fn resumo() -> Result<Option<String>, String> {
    Ok(ler(&raiz_campanhas())?.map(|c| c.resumo()))
}

/// Este comando grava ou mede? Com uma campanha aberta o boot pode não ser o
/// original, e só os `reinicio`, o `voltar` e o que só lê rodam.
fn precisa_do_original(args: &[String]) -> bool {
    let tem = |a: &str| args.iter().any(|x| x == a);
    match args.first().map(String::as_str) {
        Some("ligar" | "capturar" | "checar" | "calibrar") => true,
        Some("auto") => !tem("--plano"),
        Some("ambiente") => !tem("plano"),
        _ => false,
    }
}

/// Recusa os outros comandos que gravam ou medem com uma campanha aberta.
pub fn conferir_sem_campanha(args: &[String]) -> Result<(), String> {
    if !precisa_do_original(args) {
        return Ok(());
    }
    resumo()?.map_or(Ok(()), Err)
}

/// Diz o que falta depois de um comando.
fn anunciar(raiz: &Path, a: &Andamento) -> Result<(), String> {
    match (a, ler(raiz)?) {
        (Andamento::Voltou(None), _) => {
            println!("campanha com reinício encerrada: registro e estado iguais aos de antes");
        }
        (Andamento::Voltou(Some(aviso)), _) => {
            println!("campanha com reinício encerrada. ATENÇÃO:\n{aviso}");
        }
        (Andamento::Reiniciar, Some(c)) if !matches!(c.etapa, Etapa::Voltando(_)) => println!(
            "gravado o lado do boot {} de {}. Reinicie quando quiser (Reiniciar, não Desligar) e, em até {} min com o PC ligado, rode `nvt-medir reinicio continuar` num terminal de administrador.",
            c.feitos + 1,
            c.agenda.len(),
            LIMITE_S / 60
        ),
        (Andamento::Reiniciar, _) => println!(
            "registro de volta ao original. Reinicie (Reiniciar, não Desligar) e rode `nvt-medir voltar` para conferir."
        ),
    }
    Ok(())
}

#[cfg(test)]
mod testes;

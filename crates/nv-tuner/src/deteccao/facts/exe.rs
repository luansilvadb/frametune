//! Candidatos a exe principal (heurísticas).
//!
//! O cruzamento com o DRS (passo 2 do documento) é feito depois, na integração
//! com `nvt-drs`; aqui ficam o metadado do launcher e as heurísticas locais.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Confianca;
use super::arquivos::{Arquivo, Listagem};

/// Por que um exe virou candidato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MotivoExe {
    /// Informado pelo launcher (Epic `LaunchExecutable`, GOG `exe`, Xbox).
    Launcher,
    /// Unreal: `*-Win64-Shipping.exe` em `Binaries\Win64`.
    UnrealShipping,
    /// Unity: exe ao lado de `UnityPlayer.dll`.
    Unity,
    /// Sugerido pelo launcher (Steam `appinfo.vdf`): o que ele executa, que
    /// pode ser um bootstrap; por isso vem depois das assinaturas de engine.
    Sugerido,
    /// Maior exe fora das listas de exclusão.
    Tamanho,
    /// Maior exe com nome de cliente/launcher, de versão de teste ou que não é
    /// jogo (último recurso).
    TamanhoNomeDeCliente,
    /// Exe dentro de `engine` (pasta excluída), quando a pasta não tem outro:
    /// motores próprios põem o jogo lá (Where Winds Meet).
    PastaEngine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidatoExe {
    pub caminho: PathBuf,
    pub tamanho: u64,
    pub motivo: MotivoExe,
    pub confianca: Confianca,
}

/// Trechos de nome que excluem o exe (launchers, crash reporters, instaladores, anticheat).
const NOMES_EXCLUIDOS: &[&str] = &[
    "crashreport",
    "crash",
    "crashpad_handler",
    "unitycrashhandler",
    "helper",
    "setup",
    "unins",
    "launcher",
    "vc_redist",
    "vcredist",
    "dxsetup",
    "dotnet",
    "epicwebhelper",
    "installer",
    "updater",
    "uninstall",
    "redist",
    "easyanticheat",
    "start_protected_game",
    "beservice",
    "battleye",
    "elytra",
    "uxrender",
    "cefprocess",
    "subprocess",
    "renderer",
    "benchmark",
    "touchup",
    "cleanup",
    "report",
];

/// Exes (minúsculos, sem `.exe`) que acompanham jogos ou rodam o tempo todo e
/// nunca são o jogo: runtimes, launchers, auxiliares e utilitários. Nome exato:
/// um jogo com um destes nomes não é reconhecido pelo nome.
const NAO_SAO_JOGO: &[&str] = &[
    // Runtimes e navegadores embutidos.
    "node",
    "python",
    "pythonw",
    "java",
    "javaw",
    "keytool",
    "createdump",
    "chrome",
    "cefclient",
    "zfgamebrowser",
    "msedgewebview2",
    "qtwebengineprocess",
    "cefsharp.browsersubprocess",
    "cefprocess",
    "unrealcefsubprocess",
    // Steam.
    "steam",
    "steamwebhelper",
    "steamservice",
    "steamerrorreporter",
    "steamerrorreporter64",
    "gameoverlayui",
    "gameoverlayui64",
    "vrserver",
    "gjagent",
    // Epic.
    "epicgameslauncher",
    "epicwebhelper",
    "epiconlineservices",
    "epiconlineservicesuserhelper",
    "epiconlineservicesuihelper",
    "eosoverlayrenderer-win64-shipping",
    // Riot: o cliente não é a partida (`League of Legends.exe`).
    "riotclientservices",
    "riotclientux",
    "riotclientuxrender",
    "riotclientcrashhandler",
    "leagueclient",
    "leagueclientux",
    "leagueclientuxrender",
    "leaguecrashhandler",
    "leaguecrashhandler64",
    "vgc",
    "vgtray",
    // Battle.net, Ubisoft, EA, GOG, Rockstar e Xbox.
    "agent",
    "battle.net",
    "battle.net launcher",
    "battle.net helper",
    "upc",
    "uplay",
    "uplaywebcore",
    "ubisoftconnect",
    "ubisoftgamelauncher",
    "ubisoftgamelauncher64",
    "ubisoftextension",
    "eadesktop",
    "ealauncher",
    "ealocalhostsvc",
    "eabackgroundservice",
    "eacefsubprocess",
    "origin",
    "originwebhelperservice",
    "galaxyclient",
    "galaxyclient helper",
    "galaxyclientservice",
    "socialclubhelper",
    "rockstarservice",
    "gamingservices",
    "gamingservicesnet",
    "xboxpcapp",
    "gamelaunchhelper",
    // Relatórios de falha.
    "crashhandler",
    "crashpad_handler",
    "crashreporter",
    "crashreportclient",
    "crashreportclienteditor",
    "crashsender",
    "crashsender1402",
    "crashsender1403",
    "unitycrashhandler32",
    "unitycrashhandler64",
    "bugsplat",
    "bssndrpt",
    "bssndrpt64",
    "bugsplathd64",
    // Anticheats: o que só existe durante o jogo já é vigiado à parte.
    "easyanticheat",
    "easyanticheat_eos",
    "easyanticheat_setup",
    "easyanticheat_eos_setup",
    "beservice",
    "beservice_x64",
    // Papel de parede e sobreposições.
    "wallpaper32",
    "wallpaper64",
    "webwallpaper32",
    "webwallpaper64",
    "wallpaperservice32",
    "wallpaperservice32_c",
    "ui32",
    "winrtutil64",
    "presentmon",
    "overwolf",
    "overwolfbrowser",
    "overwolfhelper",
    "overwolfhelper64",
    "discord",
    // Ferramentas de uso geral e de mod.
    "ffmpeg",
    "ffprobe",
    "7z",
    "7za",
    "curl",
    "cmd",
    "powershell",
    "pwsh",
    "git",
    "notepad",
    "busybox",
    "busybox64",
    "bepinex.patcher",
    // Instaladores e redistribuíveis.
    "updater",
    "bootstrapper",
    "setup",
    "dxsetup",
    "oalinst",
    "ueprereqsetup_x64",
    "ue4prereqsetup_x64",
    "vcredist_x64",
    "vcredist_x86",
    "vc_redist.x64",
    "vc_redist.x86",
    "unins000",
    "uninstall",
];

/// De [`NAO_SAO_JOGO`], os que podem ser o processo do jogo quando a pasta não
/// tem outro.
const RUNTIMES: &[&str] = &["java", "javaw", "python", "pythonw"];

/// Nomes exatos (minúsculos, sem `.exe`) que só são vigiados quando não há outro
/// que possa ser o jogo: auxiliares de nome genérico e o que roda programa alheio.
const SO_SEM_OUTRO: &[&str] = &[
    "launcher",
    "editor",
    "server",
    "benchmark",
    "modkit",
    "dosbox",
    "dotnet",
];

/// Trechos de [`NOMES_EXCLUIDOS`] que não tiram da vigilância: há jogos com eles.
const NAO_CORTAM: &[&str] = &["crash", "launcher"];

/// Trechos que não são o jogo nem como último recurso da vigilância: relatórios
/// de falha, instaladores e anticheats.
const NUNCA_POR_TRECHO: &[&str] = &[
    "crashreport",
    "crashpad",
    "crashhandler",
    "setup",
    "installer",
    "unins",
    "redist",
    "easyanticheat",
    "beservice",
    "battleye",
];

/// `nome` (com ou sem `.exe`) é de um programa que nunca é o jogo?
pub fn nao_e_jogo(nome: &str) -> bool {
    NAO_SAO_JOGO.contains(&stem(&nome.to_lowercase()))
}

/// Um Java: é o jogo quando indicado pelo launcher ou o maior da pasta.
fn e_java(nome: &str) -> bool {
    matches!(stem(&nome.to_lowercase()), "java" | "javaw")
}

fn e_dosbox(nome: &str) -> bool {
    stem(nome) == "dosbox"
}

/// Como exe principal, `nome` roda programa alheio: o jogo também pode ser outro
/// exe da pasta.
pub fn roda_outro(nome: &str) -> bool {
    let nome = nome.to_lowercase();
    e_runtime(&nome) || e_dosbox(&nome)
}

fn e_runtime(nome: &str) -> bool {
    RUNTIMES.contains(&stem(nome))
}

/// `nome` (minúsculo) sem `.exe`.
fn stem(nome: &str) -> &str {
    nome.strip_suffix(".exe").unwrap_or(nome)
}

/// O que um exe da pasta pode ser, do mais para o menos provável.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Papel {
    Candidato,
    /// [`SO_SEM_OUTRO`].
    SoSemOutro,
    /// Excluído por trecho ou por pasta.
    Excluido,
    /// [`RUNTIMES`].
    Runtime,
    Nunca,
}

fn papel(nome: &str, shipping: bool, pasta_excluida: bool) -> Papel {
    let s = stem(nome);
    if e_runtime(nome) {
        Papel::Runtime
    } else if nao_e_jogo(nome) {
        Papel::Nunca
    } else if SO_SEM_OUTRO.contains(&s) {
        Papel::SoSemOutro
    } else if shipping {
        Papel::Candidato
    } else if NUNCA_POR_TRECHO.iter().any(|x| s.contains(x)) {
        Papel::Nunca
    } else if pasta_excluida
        || (NOMES_EXCLUIDOS.iter()).any(|x| !NAO_CORTAM.contains(x) && s.contains(x))
    {
        Papel::Excluido
    } else {
        Papel::Candidato
    }
}

/// Um exe da pasta, pelo nome (minúsculo).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExeVisto {
    nome: String,
    /// Unreal Shipping ou ao lado de `UnityPlayer.dll`.
    forte: bool,
    papel: Papel,
    /// `None` = visto só pelo nome (fora da listagem limitada).
    tamanho: Option<u64>,
}

impl ExeVisto {
    fn de_launcher(&self) -> bool {
        self.nome.contains("launcher")
    }

    /// Pode ser o jogo e não é de launcher.
    fn de_jogo(&self) -> bool {
        self.papel == Papel::Candidato && !self.de_launcher()
    }
}

/// Nomes de exe além dos quais a pasta conta como não listada por inteiro.
const EXES_MAX: usize = 512;

/// Nomes (minúsculos) dos exes da pasta de um jogo, só pela enumeração: nenhum
/// arquivo é aberto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExesDaPasta {
    /// Um por nome, os fortes primeiro.
    exes: Vec<ExeVisto>,
    /// A pasta foi listada por inteiro.
    pub completa: bool,
}

impl ExesDaPasta {
    pub(super) fn new(listagem: &Listagem, nomes: &HashSet<String>, completa: bool) -> Self {
        let unity = dirs_unity(listagem);
        let mut arquivos: Vec<&Arquivo> = (listagem.arquivos.iter())
            .filter(|a| a.nome.ends_with(".exe"))
            .collect();
        arquivos.sort_by_key(|a| a.pastas().count());
        let na_listagem: HashSet<&str> = arquivos.iter().map(|a| a.nome.as_str()).collect();
        // Os de fora da listagem limitada, só pelo nome.
        let mut fundos: Vec<&String> = nomes
            .iter()
            .filter(|n| !na_listagem.contains(n.as_str()))
            .collect();
        fundos.sort_unstable();
        let vistos = arquivos.into_iter().map(|a| {
            let shipping = e_unreal_shipping(a);
            ExeVisto {
                nome: a.nome.clone(),
                forte: !nao_e_jogo(&a.nome) && (shipping || unity.contains(&dir_rel(a))),
                papel: papel(&a.nome, shipping, em_pasta_excluida(a)),
                tamanho: Some(a.tamanho),
            }
        });
        let fundos = fundos.into_iter().map(|n| ExeVisto {
            nome: n.clone(),
            forte: false,
            papel: papel(n, false, false),
            tamanho: None,
        });
        // Nome repetido: vale o arquivo que mais pode ser o jogo.
        let mut exes: Vec<ExeVisto> = Vec::new();
        let mut indices = HashMap::new();
        for e in vistos.chain(fundos) {
            let i = *indices.entry(e.nome.clone()).or_insert(exes.len());
            let Some(ja) = exes.get_mut(i) else {
                exes.push(e);
                continue;
            };
            ja.forte |= e.forte;
            ja.papel = ja.papel.min(e.papel);
            ja.tamanho = ja.tamanho.max(e.tamanho);
        }
        exes.sort_by_key(|e| !e.forte);
        let completa = completa && exes.len() <= EXES_MAX;
        exes.truncate(EXES_MAX);
        Self { exes, completa }
    }

    pub fn contem(&self, nome: &str) -> bool {
        let nome = nome.to_lowercase();
        self.exes.iter().any(|e| e.nome == nome)
    }

    /// O exe indicado pelo launcher, se basta vigiar só ele: é candidato normal,
    /// não é launcher e é maior que todo outro que pode ser o jogo.
    fn indicado_basta(&self, indicado: &str) -> Option<String> {
        let indicado = indicado.to_lowercase();
        let e = (self.exes.iter())
            .find(|e| e.nome == indicado && e.de_jogo() && !nome_de_cliente(stem(&e.nome)))?;
        let mut outros = (self.exes.iter()).filter(|x| x.de_jogo() && x.nome != e.nome);
        let maior = outros.all(|x| !x.forte && x.tamanho.is_some() && x.tamanho < e.tamanho);
        (self.completa && maior).then_some(indicado)
    }

    /// Java maior que todo outro que pode ser o jogo.
    fn java_do_jogo(&self) -> impl Iterator<Item = &ExeVisto> {
        let maior = (self.exes.iter())
            .filter(|e| e.de_jogo())
            .filter_map(|e| e.tamanho)
            .max();
        (self.exes.iter()).filter(move |e| e_java(&e.nome) && e.tamanho > maior)
    }

    /// O que vigiar para saber se o jogo está aberto: só os fortes (estes e os
    /// que `curado` reconhece) ou, sem nenhum, todos os que podem ser o jogo. Um
    /// launcher não basta sozinho: sem outro, entram os de nome genérico, os
    /// excluídos por trecho ou pasta e os runtimes. O `indicado` pelo launcher
    /// basta se é o maior. Numa pasta só com o que nunca é o jogo, nada.
    pub fn a_vigiar(&self, indicado: Option<&str>, curado: impl Fn(&str) -> bool) -> Vec<String> {
        if let Some(i) = indicado.and_then(|i| self.indicado_basta(i)) {
            return vec![i];
        }
        let candidato = |e: &&ExeVisto| e.papel == Papel::Candidato;
        let mut v: Vec<&ExeVisto> = (self.exes.iter())
            .filter(|e| (e.forte && candidato(e)) || curado(&e.nome))
            .collect();
        let tem_jogo = |v: &[&ExeVisto]| v.iter().any(|e| !e.de_launcher());
        if !tem_jogo(&v) {
            // O trecho não tira o único forte.
            let forte_excluido = |e: &ExeVisto| e.forte && e.papel == Papel::Excluido;
            v.extend((self.exes.iter()).filter(|e| candidato(e) || forte_excluido(e)));
            v.extend(self.java_do_jogo());
        }
        if !tem_jogo(&v) {
            v.extend(self.exes.iter().filter(|e| match e.papel {
                Papel::SoSemOutro | Papel::Excluido => true,
                Papel::Runtime => self.completa,
                Papel::Candidato | Papel::Nunca => false,
            }));
        }
        let mut nomes = HashSet::new();
        v.retain(|e| nomes.insert(&e.nome));
        v.into_iter().map(|e| e.nome.clone()).collect()
    }
}

/// Pastas cujo conteúdo nunca é o exe do jogo.
const PASTAS_EXCLUIDAS: &[&str] = &[
    "engine",
    "_commonredist",
    "commonredist",
    "redist",
    "redistributables",
    "thirdparty",
    "cef3",
    "cef",
    "directx",
    "vcredist",
    "installer",
    "__installer",
    "support",
    "easyanticheat",
    "battleye",
    "elytra",
];

/// Nome "de cliente": rebaixado, porque costuma ser o launcher/CEF do jogo.
fn nome_de_cliente(stem: &str) -> bool {
    stem.contains("client") || stem.ends_with("ux")
}

fn em_pasta_excluida(a: &Arquivo) -> bool {
    a.pastas().any(|p| PASTAS_EXCLUIDAS.contains(&p))
}

/// Excluído só por estar sob `engine`: nenhuma outra pasta excluída no caminho.
fn so_na_pasta_engine(a: &Arquivo) -> bool {
    a.em_pasta("engine")
        && a.pastas()
            .all(|p| p == "engine" || !PASTAS_EXCLUIDAS.contains(&p))
}

/// Nome com trecho de [`NOMES_EXCLUIDOS`].
fn nome_excluido(stem: &str) -> bool {
    NOMES_EXCLUIDOS.iter().any(|x| stem.contains(x))
}

/// Versão de avaliação ao lado do jogo completo (`NFS16_trial.exe`).
fn versao_trial(stem: &str) -> bool {
    ["_trial", "-trial", " trial"]
        .iter()
        .any(|x| stem.ends_with(x))
}

/// Build de teste ou depuração (`*-Win64-Test.exe`, `*_debug.exe`).
fn build_de_teste(stem: &str) -> bool {
    ["-test", "_test", "-debug", "_debug"]
        .iter()
        .any(|x| stem.ends_with(x))
}

/// Pelo nome (com ou sem `.exe`), a sugestão do launcher pode ser o jogo: nada
/// de launcher, cliente, versão de teste ou nome genérico.
pub fn sugestao_pelo_nome(nome: &str) -> bool {
    let nome = nome.to_lowercase();
    let s = stem(&nome);
    !nao_e_jogo(&nome)
        && !nome_excluido(s)
        && !nome_de_cliente(s)
        && !versao_trial(s)
        && !build_de_teste(s)
        && !SO_SEM_OUTRO.contains(&s)
}

/// [`sugestao_pelo_nome`] e fora de pasta excluída (salvo `engine`).
fn sugestao_aceita(a: &Arquivo) -> bool {
    sugestao_pelo_nome(&a.nome) && (!em_pasta_excluida(a) || so_na_pasta_engine(a))
}

fn excluido(a: &Arquivo) -> bool {
    nome_excluido(a.nome.trim_end_matches(".exe")) || em_pasta_excluida(a)
}

fn e_unreal_shipping(a: &Arquivo) -> bool {
    let partes: Vec<&str> = a.rel.split('\\').collect();
    let n = partes.len();
    n >= 3
        && partes[n - 3] == "binaries"
        && partes[n - 2] == "win64"
        && a.nome.ends_with("-win64-shipping.exe")
        && !a.em_pasta("engine")
}

fn dir_rel(a: &Arquivo) -> &str {
    a.rel.rsplit_once('\\').map(|(d, _)| d).unwrap_or("")
}

fn dirs_unity(listagem: &Listagem) -> Vec<&str> {
    (listagem.arquivos.iter())
        .filter(|a| a.nome == "unityplayer.dll")
        .map(dir_rel)
        .collect()
}

/// O exe indicado pelo launcher não é o jogo ([`nao_e_jogo`], salvo Java)?
pub fn indicado_nao_e_jogo(exe: &Path) -> bool {
    let nome = nome_do(exe);
    nao_e_jogo(&nome) && !e_java(&nome)
}

/// O primeiro de `candidatos`, salvo se só sobrou o que nunca é o jogo.
pub(super) fn principal(candidatos: &[CandidatoExe]) -> Option<&CandidatoExe> {
    candidatos.first().filter(|c| {
        let nome = nome_do(&c.caminho);
        c.motivo != MotivoExe::TamanhoNomeDeCliente || !nao_e_jogo(&nome) || e_runtime(&nome)
    })
}

fn nome_do(caminho: &Path) -> String {
    (caminho.file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Lista candidatos em ordem de preferência (o primeiro é o exe principal provável).
pub fn candidatos(listagem: &Listagem, exe_indicado: Option<&Path>) -> Vec<CandidatoExe> {
    candidatos_com_chave(
        listagem,
        exe_indicado,
        None,
        crate::deteccao::model::pasta_canonica,
    )
}

/// `exe_sugerido`: o que o launcher executa sem provar que é o jogo
/// ([`MotivoExe::Sugerido`]).
pub(super) fn candidatos_com_chave(
    listagem: &Listagem,
    exe_indicado: Option<&Path>,
    exe_sugerido: Option<&Path>,
    chave: impl Fn(&Path) -> String,
) -> Vec<CandidatoExe> {
    let exes: Vec<&Arquivo> = listagem
        .arquivos
        .iter()
        .filter(|a| a.nome.ends_with(".exe"))
        .collect();
    let mut out: Vec<CandidatoExe> = Vec::new();
    let mut push = |a: &Arquivo, motivo, confianca| {
        if !out.iter().any(|c| c.caminho == a.caminho) {
            out.push(CandidatoExe {
                caminho: a.caminho.clone(),
                tamanho: a.tamanho,
                motivo,
                confianca,
            });
        }
    };

    if let Some(ind) = exe_indicado.filter(|i| !indicado_nao_e_jogo(i)) {
        let alvo = chave(ind);
        if let Some(a) = exes.iter().find(|a| chave(&a.caminho) == alvo) {
            push(a, MotivoExe::Launcher, Confianca::Alta);
        }
    }

    let mut ue: Vec<&&Arquivo> = exes.iter().filter(|a| e_unreal_shipping(a)).collect();
    ue.sort_by_key(|a| std::cmp::Reverse(a.tamanho));
    for a in ue {
        push(a, MotivoExe::UnrealShipping, Confianca::Alta);
    }

    let unity_dirs = dirs_unity(listagem);
    for a in &exes {
        if !excluido(a) && !nao_e_jogo(&a.nome) && unity_dirs.contains(&dir_rel(a)) {
            push(a, MotivoExe::Unity, Confianca::Alta);
        }
    }

    if let Some(sug) = exe_sugerido {
        let alvo = chave(sug);
        if let Some(a) = (exes.iter()).find(|a| chave(&a.caminho) == alvo && sugestao_aceita(a)) {
            push(a, MotivoExe::Sugerido, Confianca::Media);
        }
    }

    let mut resto: Vec<&&Arquivo> = exes.iter().filter(|a| !excluido(a)).collect();
    resto.sort_by_key(|a| (std::cmp::Reverse(a.tamanho), e_dosbox(&a.nome)));
    let rebaixado = |a: &Arquivo| {
        let s = stem(&a.nome);
        // O DOSBox maior que o resto é o jogo.
        let generico = !e_dosbox(&a.nome) && SO_SEM_OUTRO.contains(&s);
        nome_de_cliente(s) || nao_e_jogo(&a.nome) || generico || versao_trial(s)
    };
    let maior = resto.iter().find(|a| !rebaixado(a)).map(|a| a.tamanho);
    let java_do_jogo = |a: &Arquivo| e_java(&a.nome) && Some(a.tamanho) > maior;
    let (mut clientes, normais): (Vec<&&Arquivo>, Vec<_>) = resto
        .into_iter()
        .partition(|a| rebaixado(a) && !java_do_jogo(a));
    // O que nunca é o jogo, por último.
    clientes.sort_by_key(|a| (nao_e_jogo(&a.nome), !e_runtime(&a.nome)));
    for a in normais {
        push(a, MotivoExe::Tamanho, Confianca::Media);
    }
    let (nunca, clientes): (Vec<&&Arquivo>, Vec<_>) = clientes
        .into_iter()
        .partition(|a| nao_e_jogo(&a.nome) && !e_runtime(&a.nome));
    for a in clientes {
        push(a, MotivoExe::TamanhoNomeDeCliente, Confianca::Baixa);
    }
    // Sob `engine`, antes só do que nunca é o jogo.
    let mut engine: Vec<&&Arquivo> = (exes.iter())
        .filter(|a| so_na_pasta_engine(a) && !nome_excluido(stem(&a.nome)) && !nao_e_jogo(&a.nome))
        .collect();
    engine.sort_by_key(|a| std::cmp::Reverse(a.tamanho));
    for a in engine {
        push(a, MotivoExe::PastaEngine, Confianca::Baixa);
    }
    for a in nunca {
        push(a, MotivoExe::TamanhoNomeDeCliente, Confianca::Baixa);
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    fn principal_de(l: &Listagem, sugerido: Option<&str>) -> Option<(String, MotivoExe)> {
        let c = candidatos_com_chave(
            l,
            None,
            sugerido.map(Path::new),
            crate::deteccao::model::pasta_canonica,
        );
        principal(&c).map(|c| (nome_do(&c.caminho), c.motivo))
    }

    #[test]
    fn jogo_dentro_de_engine_como_where_winds_meet() {
        let l = lst(vec![
            arq(r"Engine\Binaries\Win64r\wwm.exe", 58_000_000),
            arq(r"Engine\Binaries\Win64r\UniCrashReporter.exe", 2_800_000),
            arq(r"Engine\Binaries\Win64r\cc\CCMini.exe", 400_000),
            arq(
                r"Engine\Binaries\Win64r\webviewsupport.cef904430\render.exe",
                400_000,
            ),
        ]);
        assert_eq!(
            principal_de(&l, None),
            Some(("wwm.exe".into(), MotivoExe::PastaEngine))
        );
        // Com a sugestão da Steam, a confiança sobe.
        assert_eq!(
            principal_de(&l, Some(r"X:\J\Engine\Binaries\Win64r\wwm.exe")),
            Some(("wwm.exe".into(), MotivoExe::Sugerido))
        );
    }

    #[test]
    fn engine_so_sem_outro_exe() {
        // Unreal: o exe do jogo fora de Engine continua vencendo.
        let l = lst(vec![
            arq("Jogo.exe", 300_000),
            arq(r"Engine\Binaries\Win64\Ferramenta.exe", 90_000_000),
            arq(r"Engine\Binaries\ThirdParty\Redist\x.exe", 90_000_000),
        ]);
        assert_eq!(principal_de(&l, None).unwrap().0, "jogo.exe");
        // Só o que nunca é o jogo e o que está em outra pasta excluída: nada.
        let l = lst(vec![
            arq(r"Engine\Extras\Redist\en-us\UEPrereqSetup_x64.exe", 9),
            arq(r"Engine\Binaries\Win64\CrashReportClient.exe", 9),
        ]);
        assert_eq!(principal_de(&l, None), None);
    }

    #[test]
    fn versao_trial_fica_atras_do_jogo_como_nfs_2015() {
        let l = lst(vec![
            arq("NFS16.exe", 106_474_272),
            arq("NFS16_trial.exe", 120_940_000),
            arq("ActivationUI.exe", 2_020_000),
            arq("dbxMotionPanel.exe", 594_000),
            arq(r"__Installer\Touchup.exe", 938_000),
            arq(r"__Installer\OriginThinSetup.exe", 64_170_000),
        ]);
        assert_eq!(
            principal_de(&l, None),
            Some(("nfs16.exe".into(), MotivoExe::Tamanho))
        );
        // Sozinho, o trial ainda é o jogo.
        let l = lst(vec![arq("Jogo_trial.exe", 10), arq("Setup.exe", 99)]);
        assert_eq!(principal_de(&l, None).unwrap().0, "jogo_trial.exe");
    }

    #[test]
    fn sugestao_vence_tamanho_mas_nao_engine_conhecida() {
        let l = lst(vec![arq("Grande.exe", 900), arq(r"bin\Jogo.exe", 100)]);
        assert_eq!(
            principal_de(&l, Some(r"X:\J\bin\Jogo.exe")),
            Some(("jogo.exe".into(), MotivoExe::Sugerido))
        );
        // Bootstrap na raiz de um Unreal: o Shipping vence.
        let l = lst(vec![
            arq("Jogo.exe", 300_000),
            arq(r"Jogo\Binaries\Win64\Jogo-Win64-Shipping.exe", 90_000_000),
        ]);
        assert_eq!(
            principal_de(&l, Some(r"X:\J\Jogo.exe")).unwrap().1,
            MotivoExe::UnrealShipping
        );
        // Sugestão de launcher, cliente, teste, inexistente ou em pasta excluída: ignorada.
        let l = lst(vec![
            arq("MarvelRivals_Launcher.exe", 900),
            arq("JogoClient.exe", 900),
            arq("Jogo-Win64-Test.exe", 900),
            arq(r"__Installer\Jogo.exe", 900),
            arq("Real.exe", 100),
        ]);
        for s in [
            r"X:\J\MarvelRivals_Launcher.exe",
            r"X:\J\JogoClient.exe",
            r"X:\J\Jogo-Win64-Test.exe",
            r"X:\J\__Installer\Jogo.exe",
            r"X:\J\naoexiste.exe",
        ] {
            assert_ne!(
                principal_de(&l, Some(s)).unwrap().1,
                MotivoExe::Sugerido,
                "{s}"
            );
        }
    }

    #[test]
    fn filtro_de_nome_da_sugestao() {
        for ok in ["wwm.exe", "NFS16.exe", "Jogo"] {
            assert!(sugestao_pelo_nome(ok), "{ok}");
        }
        for nao in [
            "MarvelRivals_Launcher.exe",
            "WardogsClient-Win64-Test.exe",
            "NFS16_trial.exe",
            "steam.exe",
            "launcher.exe",
            "UnityCrashHandler64.exe",
        ] {
            assert!(!sugestao_pelo_nome(nao), "{nao}");
        }
    }

    fn arq(rel: &str, tamanho: u64) -> Arquivo {
        let rel = rel.to_lowercase();
        Arquivo {
            caminho: PathBuf::from(format!(r"X:\J\{rel}")),
            nome: rel.rsplit('\\').next().unwrap().to_string(),
            rel,
            tamanho,
        }
    }

    fn lst(a: Vec<Arquivo>) -> Listagem {
        Listagem {
            arquivos: a,
            ..Default::default()
        }
    }

    #[test]
    fn unreal_como_wardogs() {
        let l = lst(vec![
            arq(
                r"Wardogs\Binaries\Win64\WardogsClient-Win64-Shipping.exe",
                229,
            ),
            arq("WardogsLauncher-Shipping.exe", 50),
            arq(r"Engine\Binaries\Win64\CrashReportClient.exe", 30),
            arq(r"Engine\Binaries\Win64\EpicWebHelper.exe", 5),
            arq(r"Elytra\Elytra-Setup.exe", 10),
            arq(
                r"Engine\Binaries\ThirdParty\CEF3\Win64\crashpad_handler.exe",
                1,
            ),
        ]);
        let c = candidatos(&l, None);
        assert_eq!(c[0].motivo, MotivoExe::UnrealShipping);
        assert!(c[0].caminho.ends_with("wardogsclient-win64-shipping.exe"));
        assert!(
            c.iter()
                .all(|x| !x.caminho.to_string_lossy().contains("crash"))
        );
        assert!(
            c.iter()
                .all(|x| !x.caminho.to_string_lossy().contains("launcher"))
        );
    }

    #[test]
    fn lol_prefere_jogo_ao_cliente() {
        let l = lst(vec![
            arq(r"Game\League of Legends.exe", 44),
            arq(r"Game\LeagueCrashHandler64.exe", 2),
            arq("LeagueClient.exe", 30),
            arq("LeagueClientUx.exe", 9),
            arq("LeagueClientUxRender.exe", 2),
            arq("LeagueCrashHandler64.exe", 2),
        ]);
        let c = candidatos(&l, None);
        assert!(c[0].caminho.ends_with("league of legends.exe"));
        assert_eq!(c[0].motivo, MotivoExe::Tamanho);
        assert!(
            c.iter()
                .all(|x| !x.caminho.to_string_lossy().contains("uxrender"))
        );
    }

    fn vigiados(l: &Listagem) -> Vec<String> {
        ExesDaPasta::new(l, &HashSet::new(), true).a_vigiar(None, |n| n == "league of legends.exe")
    }

    #[test]
    fn vigia_os_fortes_ou_tudo_o_que_pode_ser_o_jogo() {
        let wardogs = [
            arq(r"W\Binaries\Win64\WardogsClient-Win64-Shipping.exe", 9),
            arq("WardogsLauncher-Shipping.exe", 5),
            arq(r"Engine\Binaries\Win64\EpicWebHelper.exe", 5),
        ];
        assert_eq!(
            vigiados(&lst(wardogs.to_vec())),
            ["wardogsclient-win64-shipping.exe"]
        );
        let crash4 = arq(
            r"Crash4\Binaries\Win64\CrashBandicoot4-Win64-Shipping.exe",
            9,
        );
        assert_eq!(
            vigiados(&lst(vec![crash4])),
            ["crashbandicoot4-win64-shipping.exe"]
        );
        let lol = [
            arq(r"Game\League of Legends.exe", 44),
            arq("LeagueClient.exe", 30),
        ];
        assert_eq!(vigiados(&lst(lol.to_vec())), ["league of legends.exe"]);
        // O trecho "crash" não tira da vigilância, nem fora nem dentro da Unity.
        let nsane = [
            arq("CrashBandicootNSaneTrilogy.exe", 9),
            arq("crashpad_handler.exe", 1),
            arq("Menu.exe", 1),
        ];
        assert_eq!(
            vigiados(&lst(nsane.to_vec())),
            ["crashbandicootnsanetrilogy.exe", "menu.exe"]
        );
        let unity = [
            arq("CrashJogo.exe", 9),
            arq("UnityCrashHandler64.exe", 1),
            arq("UnityPlayer.dll", 30),
            arq(r"Tools\Editor.exe", 1),
        ];
        assert_eq!(vigiados(&lst(unity.to_vec())), ["crashjogo.exe"]);
        // Launcher forte não dispensa o resto; só excluídos, nada.
        let launcher = [
            arq("JogoLauncher.exe", 9),
            arq("UnityPlayer.dll", 1),
            arq(r"bin\jogo.exe", 9),
        ];
        assert_eq!(
            vigiados(&lst(launcher.to_vec())),
            ["jogolauncher.exe", "jogo.exe"]
        );
        let so_excluidos = lst(vec![arq("node.exe", 9)]);
        assert!(vigiados(&so_excluidos).is_empty());
        let parcial = ExesDaPasta::new(&so_excluidos, &HashSet::new(), false);
        assert!(parcial.a_vigiar(None, |_| false).is_empty());
    }

    fn vigia(l: &[Arquivo], indicado: Option<&str>) -> Vec<String> {
        ExesDaPasta::new(&lst(l.to_vec()), &HashSet::new(), true).a_vigiar(indicado, |_| false)
    }

    #[test]
    fn exclusao_por_trecho_e_pasta_com_recuo() {
        let indie = arq("Indie.exe", 9);
        let resto = [
            arq("IndieHelper.exe", 50),
            arq("CleanUp.exe", 50),
            arq(r"Support\Ajuda.exe", 50),
            arq("MyCrashHandler.exe", 50),
            arq("Server.exe", 50),
        ];
        assert_eq!(vigia(&[&resto[..], &[indie]].concat(), None), ["indie.exe"]);
        // Sem outro: os excluídos e os genéricos; nunca relatório ou instalador.
        let mut sem = vigia(&[&resto[..], &[arq("JogoSetup.exe", 9)]].concat(), None);
        sem.sort();
        let esperado = ["ajuda.exe", "cleanup.exe", "indiehelper.exe", "server.exe"];
        assert_eq!(sem, esperado);
        // Nome repetido fora da pasta excluída vale.
        let dois = [arq(r"Redist\Jogo.exe", 9), arq(r"bin\Jogo.exe", 9)];
        assert_eq!(vigia(&dois, None), ["jogo.exe"]);
        // O único ao lado de UnityPlayer.dll não é cortado pelo trecho.
        let unity = [
            arq("SpaceCleanup.exe", 9),
            arq("UnityPlayer.dll", 9),
            arq(r"x\Menu.exe", 9),
        ];
        assert!(vigia(&unity, None).contains(&"spacecleanup.exe".to_owned()));
    }

    #[test]
    fn genericos_e_runtimes_so_sem_outro() {
        let dotnet = arq(r"dotnet\dotnet.exe", 150);
        let tmodloader = [
            dotnet.clone(),
            arq(r"dotnet\shared\createdump.exe", 60),
            arq(r"LaunchUtils\busybox64.exe", 700),
        ];
        assert_eq!(vigia(&tmodloader, None), ["dotnet.exe"]);
        assert_eq!(
            principal(&candidatos(&lst(tmodloader.to_vec()), None)),
            None
        );
        for n in ["dotnet", "dosbox", "Launcher", "Editor", "Server", "ModKit"] {
            let e = arq(&format!("{n}.exe"), 900);
            let nome = e.nome.clone();
            assert_eq!(vigia(std::slice::from_ref(&e), None), [nome]);
            assert_eq!(vigia(&[e, arq("Indie.exe", 1)], None), ["indie.exe"]);
        }
        // Só launcher não conta como outro.
        assert_eq!(
            vigia(&[arq("JogoLauncher.exe", 9), dotnet], None),
            ["jogolauncher.exe", "dotnet.exe"]
        );
        // Pasta só com excluídos: só os runtimes.
        let so = ["node.exe", "crashpad_handler.exe", "setup.exe", "steam.exe"];
        let so: Vec<_> = so.iter().map(|n| arq(n, 9)).collect();
        assert!(vigia(&so, None).is_empty());
        assert_eq!(principal(&candidatos(&lst(so.clone()), None)), None);
        for n in ["java.exe", "javaw.exe", "python.exe", "pythonw.exe"] {
            let com = [&so[..], &[arq(n, 1)]].concat();
            assert_eq!(vigia(&com, None), [n]);
            let c = candidatos(&lst(com), None);
            assert!(principal(&c).unwrap().caminho.ends_with(n));
        }
    }

    #[test]
    fn java_e_o_jogo_se_indicado_ou_maior_da_pasta() {
        let pasta = |jogo: u64| {
            [
                arq("Jogo.exe", jogo),
                arq("JogoLauncher.exe", 900),
                arq(r"jre\bin\javaw.exe", 50),
                arq(r"jre\bin\keytool.exe", 20),
            ]
        };
        let primeiro = |l: &[Arquivo], ind: Option<&str>| {
            let c = candidatos(&lst(l.to_vec()), ind.map(Path::new));
            nome_do(&c[0].caminho)
        };
        let v = vigia(&pasta(10), None);
        assert_eq!(v, ["jogo.exe", "jogolauncher.exe", "javaw.exe"]);
        assert_eq!(primeiro(&pasta(10), None), "javaw.exe");
        for empate in [50, 60] {
            let v = vigia(&pasta(empate), None);
            assert_eq!(v, ["jogo.exe", "jogolauncher.exe"]);
            assert_eq!(primeiro(&pasta(empate), None), "jogo.exe");
        }
        let javaw = r"X:\J\jre\bin\javaw.exe";
        assert!(!indicado_nao_e_jogo(Path::new(javaw)));
        assert_eq!(primeiro(&pasta(60), Some(javaw)), "javaw.exe");
        assert!(indicado_nao_e_jogo(Path::new("keytool.exe")));
        assert!(indicado_nao_e_jogo(Path::new("python.exe")));
    }

    #[test]
    fn indicado_maior_basta() {
        let pasta = [
            arq("Indie.exe", 9),
            arq("Menu.exe", 5),
            arq("JogoLauncher.exe", 90),
            arq("ffmpeg.exe", 90),
        ];
        assert_eq!(vigia(&pasta, Some("INDIE.EXE")), ["indie.exe"]);
        let todos = ["indie.exe", "menu.exe", "jogolauncher.exe"];
        for outro in ["Menu.exe", "JogoLauncher.exe", "fora.exe"] {
            assert_eq!(vigia(&pasta, Some(outro)).len(), todos.len(), "{outro}");
        }
        // Com forte, não.
        let forte = arq(r"J\Binaries\Win64\J-Win64-Shipping.exe", 1);
        let com = [&pasta[..], &[forte]].concat();
        assert_eq!(vigia(&com, Some("Indie.exe")), ["j-win64-shipping.exe"]);
        // Nem com a listagem incompleta ou exe de tamanho desconhecido.
        let l = lst(pasta.to_vec());
        for (nomes, completa) in [(&[][..], false), (&["fundo.exe"], true)] {
            let nomes = nomes.iter().map(|n: &&str| (*n).to_owned()).collect();
            let e = ExesDaPasta::new(&l, &nomes, completa);
            assert!(e.a_vigiar(Some("Indie.exe"), |_| false).len() >= todos.len());
        }
    }

    #[test]
    fn nomes_demais_contam_como_listagem_incompleta() {
        let muitos: Vec<_> = (0..600).map(|i| arq(&format!("a{i}.exe"), 1)).collect();
        let e = ExesDaPasta::new(&lst(muitos), &HashSet::new(), true);
        assert!(!e.completa);
        assert_eq!(e.exes.len(), EXES_MAX);
        // Os de fora da listagem limitada entram pelo nome.
        let fundos = HashSet::from(["fundo.exe".to_owned()]);
        let e = ExesDaPasta::new(&lst(vec![]), &fundos, true);
        assert_eq!(e.a_vigiar(None, |_| false), ["fundo.exe"]);
    }

    #[test]
    fn exclusao_por_nome_exato() {
        for n in [
            "LeagueClientUx.exe",
            "NODE.EXE",
            "wallpaper64.exe",
            "vgtray",
        ] {
            assert!(nao_e_jogo(n), "{n}");
        }
        for n in [
            "League of Legends.exe",
            "CrashBandicoot.exe",
            "nodes.exe",
            "Agent47.exe",
        ] {
            assert!(!nao_e_jogo(n), "{n}");
        }
        let l = lst(vec![arq("node.exe", 80), arq("Jogo.exe", 1)]);
        let c = candidatos(&l, Some(Path::new(r"X:\J\node.exe")));
        assert!(c[0].caminho.ends_with("jogo.exe"));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn unity_e_indicado() {
        let l = lst(vec![
            arq("Jogo.exe", 1),
            arq("UnityPlayer.dll", 30),
            arq("UnityCrashHandler64.exe", 2),
            arq(r"Outro\Grande.exe", 100),
        ]);
        let c = candidatos(&l, None);
        assert_eq!(c[0].motivo, MotivoExe::Unity);
        let c = candidatos(&l, Some(Path::new(r"X:\J\outro\grande.exe")));
        assert_eq!(c[0].motivo, MotivoExe::Launcher);
    }
}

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

/// Acrescenta `arquivos` na ordem; um caminho que já entrou não entra de novo.
fn incluir<'a>(
    out: &mut Vec<CandidatoExe>,
    arquivos: impl IntoIterator<Item = &'a Arquivo>,
    motivo: MotivoExe,
    confianca: Confianca,
) {
    for a in arquivos {
        if !out.iter().any(|c| c.caminho == a.caminho) {
            out.push(CandidatoExe {
                caminho: a.caminho.clone(),
                tamanho: a.tamanho,
                motivo,
                confianca,
            });
        }
    }
}

/// O exe indicado pelo launcher, se está na pasta e pode ser o jogo.
fn exe_do_launcher<'a>(
    exes: &[&'a Arquivo],
    exe_indicado: Option<&Path>,
    chave: &impl Fn(&Path) -> String,
) -> Option<&'a Arquivo> {
    let alvo = chave(exe_indicado.filter(|i| !indicado_nao_e_jogo(i))?);
    exes.iter().copied().find(|a| chave(&a.caminho) == alvo)
}

/// Os `*-Win64-Shipping.exe` da Unreal, o maior primeiro.
fn unreal_por_tamanho<'a>(exes: &[&'a Arquivo]) -> Vec<&'a Arquivo> {
    let mut ue: Vec<&Arquivo> = (exes.iter().copied())
        .filter(|a| e_unreal_shipping(a))
        .collect();
    ue.sort_by_key(|a| std::cmp::Reverse(a.tamanho));
    ue
}

/// Os exes ao lado de `UnityPlayer.dll`, na ordem da listagem.
fn exes_unity<'a>(listagem: &Listagem, exes: &[&'a Arquivo]) -> Vec<&'a Arquivo> {
    let unity_dirs = dirs_unity(listagem);
    (exes.iter().copied())
        .filter(|a| !excluido(a) && !nao_e_jogo(&a.nome) && unity_dirs.contains(&dir_rel(a)))
        .collect()
}

/// O exe sugerido pelo launcher, se está na pasta e a sugestão é aceita.
fn exe_da_sugestao<'a>(
    exes: &[&'a Arquivo],
    exe_sugerido: Option<&Path>,
    chave: &impl Fn(&Path) -> String,
) -> Option<&'a Arquivo> {
    let alvo = chave(exe_sugerido?);
    (exes.iter().copied()).find(|a| chave(&a.caminho) == alvo && sugestao_aceita(a))
}

/// Pelo nome, o exe vai para depois dos outros na escolha por tamanho.
fn rebaixado(a: &Arquivo) -> bool {
    let s = stem(&a.nome);
    // O DOSBox maior que o resto é o jogo.
    let generico = !e_dosbox(&a.nome) && SO_SEM_OUTRO.contains(&s);
    nome_de_cliente(s) || nao_e_jogo(&a.nome) || generico || versao_trial(s)
}

/// Os exes fora das exclusões em dois grupos, os normais e os rebaixados pelo
/// nome, cada um do maior para o menor.
fn por_tamanho<'a>(exes: &[&'a Arquivo]) -> (Vec<&'a Arquivo>, Vec<&'a Arquivo>) {
    let mut resto: Vec<&Arquivo> = (exes.iter().copied()).filter(|a| !excluido(a)).collect();
    resto.sort_by_key(|a| (std::cmp::Reverse(a.tamanho), e_dosbox(&a.nome)));
    let maior = resto.iter().find(|a| !rebaixado(a)).map(|a| a.tamanho);
    let java_do_jogo = |a: &Arquivo| e_java(&a.nome) && Some(a.tamanho) > maior;
    let (mut clientes, normais): (Vec<&Arquivo>, Vec<_>) = resto
        .into_iter()
        .partition(|a| rebaixado(a) && !java_do_jogo(a));
    // O que nunca é o jogo, por último.
    clientes.sort_by_key(|a| (nao_e_jogo(&a.nome), !e_runtime(&a.nome)));
    (normais, clientes)
}

/// Os exes de `engine` que podem ser o jogo, o maior primeiro.
fn engine_por_tamanho<'a>(exes: &[&'a Arquivo]) -> Vec<&'a Arquivo> {
    let mut engine: Vec<&Arquivo> = (exes.iter().copied())
        .filter(|a| so_na_pasta_engine(a) && !nome_excluido(stem(&a.nome)) && !nao_e_jogo(&a.nome))
        .collect();
    engine.sort_by_key(|a| std::cmp::Reverse(a.tamanho));
    engine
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
    let (normais, rebaixados) = por_tamanho(&exes);
    let (nunca, clientes): (Vec<&Arquivo>, Vec<_>) = rebaixados
        .into_iter()
        .partition(|a| nao_e_jogo(&a.nome) && !e_runtime(&a.nome));

    let mut out = Vec::new();
    let launcher = exe_do_launcher(&exes, exe_indicado, &chave);
    incluir(&mut out, launcher, MotivoExe::Launcher, Confianca::Alta);
    let unreal = unreal_por_tamanho(&exes);
    incluir(&mut out, unreal, MotivoExe::UnrealShipping, Confianca::Alta);
    let unity = exes_unity(listagem, &exes);
    incluir(&mut out, unity, MotivoExe::Unity, Confianca::Alta);
    let sugerido = exe_da_sugestao(&exes, exe_sugerido, &chave);
    incluir(&mut out, sugerido, MotivoExe::Sugerido, Confianca::Media);
    incluir(&mut out, normais, MotivoExe::Tamanho, Confianca::Media);
    incluir(
        &mut out,
        clientes,
        MotivoExe::TamanhoNomeDeCliente,
        Confianca::Baixa,
    );
    // Sob `engine`, antes só do que nunca é o jogo.
    let engine = engine_por_tamanho(&exes);
    incluir(&mut out, engine, MotivoExe::PastaEngine, Confianca::Baixa);
    incluir(
        &mut out,
        nunca,
        MotivoExe::TamanhoNomeDeCliente,
        Confianca::Baixa,
    );
    out
}

//! Pontos que gravam, apagam, executam processo ou usam a rede, no código de
//! produção, ligados às chaves do registro (`regras/funcionalidades.toml`).
//! Falha com arquivo novo, contagem diferente ou chave sem dono.
//!
//! Escapam: nomes trocados por `as`, macros, dependências, chamadas por
//! ponteiro, scripts e o instalador; e, num arquivo já listado, trocar um ponto
//! por outro do mesmo tipo.

mod varredura;

use std::collections::{BTreeMap, BTreeSet};

use varredura::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tipo {
    Escrita,
    Rede,
    Executa,
}
use Tipo::{Escrita, Executa, Rede};

impl Tipo {
    fn prefixo(self) -> &'static str {
        match self {
            Escrita => "escrita",
            Rede => "rede",
            Executa => "executa",
        }
    }
}

/// Palavras procuradas (palavra inteira, em código sem strings nem `use`).
#[rustfmt::skip]
const TERMOS: &[(Tipo, &[&str])] = &[
    (Escrita, &[
        // Biblioteca padrão.
        "fs::write", "fs::rename", "fs::copy", "remove_file", "remove_dir", "remove_dir_all",
        "create_dir", "create_dir_all", "DirBuilder", "hard_link", "symlink_file", "symlink_dir",
        "set_permissions", "File::create", "File::create_new", ".write(true)", ".append(true)",
        ".create(true)", ".create_new(true)", ".truncate(true)", "access_mode", "set_len", "rolling",
        // Win32: arquivos, ACL, Registro, mouse, tela, energia.
        "CreateFileW", "WriteFile", "MoveFileW", "MoveFileExW", "ReplaceFileW", "CopyFileW",
        "CopyFileExW", "DeleteFileW", "CreateDirectoryW", "RemoveDirectoryW", "CreateHardLinkW",
        "CreateSymbolicLinkW", "SetFileAttributesW", "SetFileInformationByHandle",
        "SetSecurityInfo", "SetNamedSecurityInfoW", "SetFileSecurityW", "SetKernelObjectSecurity",
        "SetTokenInformation", "WritePrivateProfileStringW", "RegSetValueExW", "RegSetKeyValueW",
        "RegCreateKeyExW", "RegDeleteKeyW", "RegDeleteKeyExW", "RegDeleteTreeW", "RegDeleteValueW",
        "set_value", "set_raw_value", "create_subkey", "create_subkey_with_flags", "delete_value",
        "delete_subkey", "delete_subkey_all", "SystemParametersInfoW", "ChangeDisplaySettingsW",
        "ChangeDisplaySettingsExW", "SetDisplayConfig", "PowerSetActiveScheme",
        "PowerWriteACValueIndex", "PowerWriteDCValueIndex",
        // Driver NVIDIA.
        "DRS_SAVE_SETTINGS", "DRS_SET_SETTING", "DRS_CREATE_PROFILE", "DRS_CREATE_APPLICATION",
        "DRS_DELETE_PROFILE", "DRS_DELETE_APPLICATION", "DRS_DELETE_PROFILE_SETTING",
        "DRS_RESTORE_PROFILE_DEFAULT_SETTING", "set_setting", "set_setting_u32", "delete_setting",
        "restore_setting_default", "create_profile", "create_application", "delete_profile",
        "delete_application",
        // Funções do projeto que gravam.
        ".escrita(", "gravar_setting", "remover_setting", "criar_perfil", "criar_aplicacao",
        "gravar_duravel", "gravar_se_mudou", "gravar_atomico", "gravar_atomico_privado",
        "gravar_arquivo", "criar_arquivo_privado", "criar_seguro", "definir_dono_padrao",
        "gravar_captura", "gravar_directx", "arquivo::gravar", "backup::criar",
    ]),
    (Rede, &[
        "WinHttpOpen", "WinHttpConnect", "WinHttpOpenRequest", "WinHttpSendRequest",
        "InternetOpenW", "InternetOpenUrlW", "URLDownloadToFileW", "WSAStartup", "WSASocketW",
        "TcpStream", "TcpListener", "UdpSocket", "ToSocketAddrs", "reqwest", "ureq", "hyper",
    ]),
    (Executa, &[
        "Command::new", "CreateProcessW", "CreateProcessA", "CreateProcessAsUserW",
        "CreateProcessWithTokenW", "CreateProcessWithLogonW", "ShellExecuteW", "ShellExecuteExW",
        "WinExec", "TerminateProcess", "CreateServiceW", "StartServiceW", "ServiceManager",
        "ExitWindowsEx", "InitiateSystemShutdownExW", "StartTraceW",
    ]),
];

/// (arquivo, tipo, pontos, chaves do registro). Sem chaves: o motivo está em
/// [`SEM_EFEITO`].
#[rustfmt::skip]
const PONTOS: &[(&str, Tipo, usize, &[&str])] = &[
    ("crates/nvt-agente/src/config_jogo/armazem.rs", Escrita, 1, &[
        "arquivos-de-jogo", "GameSettings.ini", "TASystemSettings.ini", "localconfig.vdf",
    ]),
    ("crates/nvt-agente/src/config_jogo/execucao.rs", Escrita, 5, &[
        "arquivos-de-jogo", "agente/backups",
    ]),
    ("crates/nvt-agente/src/windows.rs", Escrita, 10, &["agente/estado.json", "restauracao-msi.log"]),
    ("crates/nvt-assinar/src/main.rs", Escrita, 3, &["chave-de-assinatura", "assinaturas"]),
    ("crates/nvt-detect/src/facts/arquivos.rs", Escrita, 1, &[]),
    ("crates/nvt-drs/src/drs.rs", Escrita, 24, &["driver"]),
    ("crates/nvt-drs/src/ffi.rs", Escrita, 11, &["driver"]),
    ("crates/nvt-drs/src/snapshot.rs", Escrita, 5, &["driver"]),
    ("crates/nvt-engine/src/engine/conciliacao.rs", Escrita, 2, &["driver"]),
    ("crates/nvt-engine/src/engine/construcao.rs", Escrita, 6, &["driver"]),
    ("crates/nvt-engine/src/engine/planejamento.rs", Escrita, 4, &["driver"]),
    ("crates/nvt-engine/src/engine/restauracao.rs", Escrita, 2, &["driver"]),
    ("crates/nvt-engine/src/estado.rs", Escrita, 21, &[
        "estado.json", "estado.anterior.json", "snapshot-original.json", "snapshot-perdido.json",
        "perfis-criados.json", "proveniencia.json",
    ]),
    ("crates/nvt-engine/src/store.rs", Escrita, 5, &["driver"]),
    ("crates/nvt-ipc/src/pipe.rs", Escrita, 2, &[]),
    ("crates/nvt-jogocfg/src/arquivo.rs", Escrita, 4, &[
        "arquivos-de-jogo", "GameSettings.ini", "TASystemSettings.ini", "localconfig.vdf",
    ]),
    ("crates/nvt-jogocfg/src/backup.rs", Escrita, 4, &["agente/backups"]),
    ("crates/nvt-manutencao/src/windows.rs", Escrita, 2, &["temporarios"]),
    ("crates/nvt-medicao/src/etw.rs", Executa, 1, &["sessao-etw"]),
    ("crates/nvt-medicao/src/persistencia.rs", Escrita, 6, &["partidas"]),
    ("crates/nvt-service/src/atualizacao/arquivo.rs", Escrita, 10, &["atualizacao/downloads"]),
    ("crates/nvt-service/src/atualizacao/fachadas.rs", Escrita, 1, &["atualizacao/estado.json"]),
    ("crates/nvt-service/src/atualizacao/http.rs", Rede, 4, &[
        "github", "github/atualizacao.json", "github/atualizacao.json.minisig", "github/msi",
        "laboratorio",
    ]),
    ("crates/nvt-service/src/atualizacao/lancador.rs", Executa, 2, &[
        "msiexec.exe", "nvt-agente.exe",
    ]),
    ("crates/nvt-service/src/diretorio/criacao.rs", Escrita, 9, &[
        "pasta-de-dados", "snapshot-perdido.json",
    ]),
    ("crates/nvt-service/src/diretorio/posse.rs", Escrita, 3, &["pasta-de-dados"]),
    ("crates/nvt-service/src/diretorio/verificacao.rs", Escrita, 1, &[]),
    ("crates/nvt-service/src/logs.rs", Escrita, 4, &["logs"]),
    ("crates/nvt-service/src/main.rs", Escrita, 1, &["pasta-de-dados"]),
    ("crates/nvt-service/src/nucleo.rs", Escrita, 8, &["servico.json", "servico.anterior.json"]),
    ("crates/nvt-service/src/saude.rs", Escrita, 1, &["manutencao.json"]),
    ("crates/nvt-service/src/usuario.rs", Escrita, 1, &["usuarios.json"]),
    ("crates/nvt-service/src/vigia.rs", Escrita, 1, &[]),
    ("crates/nvt-ui/src/abrir.rs", Executa, 1, &["ms-settings"]),
    ("crates/nvt-ui/src/local/preferencias_ui.rs", Escrita, 3, &["ui.json"]),
    ("crates/nvt-windows/src/mouse.rs", Escrita, 2, &["windows", "windows/mouse_aceleracao"]),
    ("crates/nvt-windows/src/registro.rs", Escrita, 8, &[
        "windows", "windows/HKCU", "windows/gamedvr_captura_historica",
        "windows/dx_swap_effect_upgrade",
    ]),
    ("crates/nvt-windows/src/tela.rs", Escrita, 1, &["windows", "windows/tela_refresh"]),
];

/// Arquivos listados sem chave: por que o ponto não grava.
#[rustfmt::skip]
const SEM_EFEITO: &[(&str, &str)] = &[
    ("crates/nvt-detect/src/facts/arquivos.rs", "abre pastas só para leitura"),
    ("crates/nvt-ipc/src/pipe.rs", "canal local entre a UI, o agente e o serviço"),
    ("crates/nvt-service/src/diretorio/verificacao.rs", "abre só para ler dono e permissões"),
    ("crates/nvt-service/src/vigia.rs", "abre a pasta do driver só para receber avisos"),
];

/// Chaves cujo ponto não está no Rust: instalador, scripts e CI.
#[rustfmt::skip]
const FORA_DO_RUST: &[(Tipo, &str)] = &[
    (Escrita, "instalacao"),
    (Escrita, "registro/Run"),
    (Escrita, "servico-do-windows"),
    (Rede, "publicacao-github"),
    (Rede, "wix"),
];

const O_QUE_FAZER: &str = "O que fazer: descreva o que o código faz numa entrada de \
    regras/funcionalidades.toml (nova, ou a que já existe), com a chave em `cobre`, e acerte a \
    linha do arquivo em PONTOS, em crates/nvt-core/tests/pontos.rs. Ver CONTRIBUTING.md, \
    \"Registro do que o app faz\".";

/// Nomes trazidos de `std::fs` que, sozinhos, não dá para procurar.
fn importados_de_fs(uso: &str) -> usize {
    if !uso.contains("std::fs") {
        return 0;
    }
    ["write", "rename", "copy"]
        .iter()
        .map(|n| posicoes(uso, n).len())
        .sum()
}

/// Tira os `use ..;` e devolve quantos nomes perigosos eles trazem.
fn sem_use(codigo: &str) -> (String, usize) {
    let mut s = String::new();
    let mut importados = 0;
    let mut resto = codigo;
    while let Some(&i) = posicoes(resto, "use").first() {
        s += &resto[..i];
        // `impl Trait + use<>` não é importação.
        let fim = match resto[i..].find(';') {
            Some(f) if !resto[i + 3..].trim_start().starts_with('<') => {
                importados += importados_de_fs(&resto[i..i + f]);
                i + f + 1
            }
            _ => i + 3,
        };
        resto = &resto[fim..];
    }
    (s + resto, importados)
}

type Termos = Vec<(&'static str, usize)>;

fn contar(codigo: &str) -> BTreeMap<Tipo, Termos> {
    let (codigo, importados) = sem_use(codigo);
    let mut r: BTreeMap<Tipo, Termos> = BTreeMap::new();
    if importados > 0 {
        r.entry(Escrita)
            .or_default()
            .push(("use std::fs", importados));
    }
    for (tipo, termos) in TERMOS {
        for termo in *termos {
            // Declaração (`fn x`) não é ponto; a chamada é.
            let n = posicoes(&codigo, termo)
                .into_iter()
                .filter(|i| !codigo[..*i].ends_with("fn "))
                .count();
            if n > 0 {
                r.entry(*tipo).or_default().push((termo, n));
            }
        }
    }
    r
}

type Achados = BTreeMap<(String, Tipo), Termos>;

/// O que a tabela diz × o que o código tem.
fn conferir(achados: &Achados, tabela: &[(&str, Tipo, usize, &[&str])]) -> Vec<String> {
    let mut erros = Vec::new();
    for ((arquivo, tipo), termos) in achados {
        let n: usize = termos.iter().map(|(_, n)| n).sum();
        let quais: Vec<_> = termos.iter().map(|(t, n)| format!("{t} ×{n}")).collect();
        let quais = quais.join(", ");
        let tipo_txt = tipo.prefixo();
        match tabela.iter().find(|l| l.0 == arquivo && l.1 == *tipo) {
            None => erros.push(format!(
                "(\"{arquivo}\", {tipo:?}, {n}, &[]) não está em PONTOS: {quais}"
            )),
            Some(l) if n > l.2 => erros.push(format!(
                "{arquivo}: {n} ponto(s) de {tipo_txt}, e PONTOS diz {}: {quais}",
                l.2
            )),
            Some(l) if n < l.2 => erros.push(format!(
                "{arquivo}: só {n} ponto(s) de {tipo_txt}; baixe o {} em PONTOS: {quais}",
                l.2
            )),
            Some(_) => {}
        }
    }
    for l in tabela {
        if !achados.contains_key(&(l.0.to_owned(), l.1)) {
            erros.push(format!(
                "{}: não tem mais ponto de {}; tire de PONTOS",
                l.0,
                l.1.prefixo()
            ));
        }
    }
    erros
}

#[test]
fn todo_ponto_que_grava_executa_ou_usa_rede_esta_na_tabela() {
    let mut achados = Achados::new();
    for f in producao() {
        for (tipo, termos) in contar(&f.codigo) {
            achados.insert((f.arquivo.clone(), tipo), termos);
        }
    }
    falhar(&conferir(&achados, PONTOS), O_QUE_FAZER);
}

#[test]
fn toda_linha_aponta_chaves_do_registro() {
    let mut erros = Vec::new();
    let mut vistas = BTreeSet::new();
    for (arquivo, tipo, _, lista) in PONTOS {
        if !vistas.insert((arquivo, tipo)) {
            erros.push(format!("{arquivo}: linha repetida em PONTOS"));
        }
        let motivo = SEM_EFEITO
            .iter()
            .any(|(a, m)| a == arquivo && !m.is_empty());
        if lista.is_empty() && !motivo {
            erros.push(format!(
                "{arquivo}: precisa de chaves do registro, ou do motivo em SEM_EFEITO se não grava"
            ));
        }
        let existentes = chaves(tipo.prefixo());
        for c in lista.iter().filter(|c| !existentes.contains(**c)) {
            erros.push(format!(
                "{arquivo}: nenhuma entrada do registro cobre {}:{c}",
                tipo.prefixo()
            ));
        }
    }
    for (a, _) in SEM_EFEITO {
        if !PONTOS.iter().any(|l| l.0 == *a && l.3.is_empty()) {
            erros.push(format!("{a}: sobra em SEM_EFEITO"));
        }
    }
    falhar(&erros, O_QUE_FAZER);
}

#[test]
fn toda_chave_do_registro_tem_ponto_no_codigo() {
    let mut erros = Vec::new();
    for tipo in [Escrita, Rede, Executa] {
        for c in chaves(tipo.prefixo()) {
            let fora = FORA_DO_RUST.contains(&(tipo, c.as_str()));
            let dentro = PONTOS
                .iter()
                .any(|l| l.1 == tipo && l.3.contains(&c.as_str()));
            if fora == dentro {
                erros.push(format!(
                    "{}:{c}: deve estar em PONTOS ou em FORA_DO_RUST (só um dos dois)",
                    tipo.prefixo()
                ));
            }
        }
    }
    for (tipo, c) in FORA_DO_RUST {
        if !chaves(tipo.prefixo()).contains(*c) {
            erros.push(format!("{}:{c}: sobra em FORA_DO_RUST", tipo.prefixo()));
        }
    }
    falhar(&erros, O_QUE_FAZER);
}

#[test]
fn o_detector_acha_o_que_deve() {
    for (fonte, esperado) in [
        ("fn f() { std::fs\n    ::write(a, b); }", 1),
        ("use std::fs::{self, write};\nfn f() { write(a); }", 1),
        ("use std::fs::remove_file;\nfn f() { remove_file(a); }", 1),
        ("fn f() -> impl X + use<> { fs::write(a) }", 1),
        ("// fs::write(a)\nlet s = \"fs::write(a)\";", 0),
        (
            "fn create_profile() {}\nfn g(s: S) { s.create_profile() }",
            1,
        ),
        ("OpenOptions::new()\n  .write(true)\n  .create_new(true)", 2),
        ("OpenOptions::new().read(true)", 0),
        (
            "#[cfg(test)]\nmod t { fn f() { fs::write(a); } }\nfn g() { fs::copy(a); }",
            1,
        ),
        // Campo de teste não leva o resto do arquivo junto.
        (
            "struct S {\n  #[cfg(test)]\n  a: u8,\n}\nfn g() { fs::write(a); }",
            1,
        ),
        (
            "struct S {\n  #[cfg(test)]\n  a: u8\n}\nfn g() { fs::write(a); }",
            1,
        ),
    ] {
        let n: usize = contar(&Fonte::de(fonte).codigo)
            .values()
            .flatten()
            .map(|(_, n)| n)
            .sum();
        assert_eq!(n, esperado, "{fonte}");
    }
}

#[test]
fn a_conferencia_falha_quando_deve() {
    let tabela: &[(&str, Tipo, usize, &[&str])] = &[("a.rs", Escrita, 1, &["x"])];
    let com = |arq: &str, n| Achados::from([((arq.to_owned(), Escrita), vec![("fs::write", n)])]);
    assert!(conferir(&com("a.rs", 1), tabela).is_empty());
    assert!(conferir(&com("a.rs", 2), tabela)[0].contains("PONTOS diz 1"));
    assert!(conferir(&com("a.rs", 0), tabela)[0].contains("baixe"));
    let novo = conferir(&com("b.rs", 1), tabela);
    assert!(novo[0].contains("não está em PONTOS") && novo[1].contains("não tem mais"));
}

//! Abrir o app depois de instalar, sem um segundo UAC.
//!
//! - [`abrir_para`]: chamado pelo MSI (ação *commit*, como SYSTEM) com o SID
//!   de quem instalou. Cria uma tarefa de uso único que abre este executável
//!   na sessão desse usuário com privilégio mais alto, roda e apaga a tarefa
//!   (apagar não encerra o processo já aberto).
//! - [`instalar_e_esperar`]: roda numa cópia do executável fora da pasta do
//!   programa. Chama o `msiexec`, espera e, se a instalação não terminou bem,
//!   reabre a versão que ficou instalada. No sucesso quem abre é o MSI.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Nome da tarefa temporária. Diferente da tarefa de logon (`nv-tuner`).
pub const NOME_TAREFA: &str = "nv-tuner-abrir";

/// Processo de console sem janela piscando.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// SID de um usuário comum (`S-1-5-21-...`). Contas de serviço e qualquer
/// outra coisa são recusadas.
pub fn sid_valido(sid: &str) -> bool {
    let Some(resto) = sid.strip_prefix("S-1-5-21-") else {
        return false;
    };
    !resto.is_empty()
        && resto
            .split('-')
            .all(|p| !p.is_empty() && p.len() <= 10 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn escapar_xml(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => r.push_str("&amp;"),
            '<' => r.push_str("&lt;"),
            '>' => r.push_str("&gt;"),
            '"' => r.push_str("&quot;"),
            '\'' => r.push_str("&apos;"),
            _ => r.push(c),
        }
    }
    r
}

/// XML da tarefa: sem gatilho, só sob demanda, na sessão interativa do
/// usuário, privilégio mais alto, sem limite de tempo (o padrão de 72 h
/// fecharia o app) e prioridade normal (o padrão 7 é baixa).
pub fn xml_tarefa(sid: &str, exe: &Path) -> String {
    let pasta = exe.parent().unwrap_or(Path::new(""));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Abre o FrameTune depois de instalar. Temporária.</Description></RegistrationInfo>
  <Principals>
    <Principal id="Usuario">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Usuario">
    <Exec>
      <Command>{exe}</Command>
      <WorkingDirectory>{pasta}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        sid = escapar_xml(sid),
        exe = escapar_xml(&exe.to_string_lossy()),
        pasta = escapar_xml(&pasta.to_string_lossy()),
    )
}

fn schtasks(args: &[&std::ffi::OsStr]) -> bool {
    let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join(r"System32\schtasks.exe");
    Command::new(exe)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

/// Abre este executável na sessão do usuário `sid`, como administrador se
/// ele for um. Falhas são ignoradas: abrir é cortesia, não parte da instalação.
pub fn abrir_para(sid: &str) {
    if !sid_valido(sid) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let arquivo = crate::motor::estado::pasta_dados().join("abrir-tarefa.xml");
    // UTF-16 LE com BOM, como o schtasks /XML espera.
    let bytes: Vec<u8> = std::iter::once(0xFEFF_u16)
        .chain(xml_tarefa(sid, &exe).encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    if std::fs::write(&arquivo, bytes).is_err() {
        return;
    }
    let nome = std::ffi::OsStr::new(NOME_TAREFA);
    let criada = schtasks(&[
        "/Create".as_ref(),
        "/TN".as_ref(),
        nome,
        "/XML".as_ref(),
        arquivo.as_os_str(),
        "/F".as_ref(),
    ]);
    let _ = std::fs::remove_file(&arquivo);
    if criada {
        schtasks(&["/Run".as_ref(), "/TN".as_ref(), nome]);
        // Margem para o Agendador iniciar o processo antes de apagar.
        std::thread::sleep(std::time::Duration::from_secs(1));
        schtasks(&["/Delete".as_ref(), "/TN".as_ref(), nome, "/F".as_ref()]);
    }
}

/// A versão antiga deve ser reaberta? Sucesso (com ou sem reinício pendente)
/// não: a ação do MSI já abre a nova. Qualquer outro código (cancelado,
/// falhou, outra instalação em andamento...) sim.
pub fn reabrir_antiga(codigo: Option<i32>) -> bool {
    !matches!(codigo, Some(0 | 1641 | 3010))
}

/// Executável da cópia de espera, na pasta dos downloads.
pub fn caminho_espera(pasta: &Path) -> PathBuf {
    pasta.join("nv-tuner-espera.exe")
}

/// Roda o MSI `msi` (que tem de estar em `pasta`) e espera. Se não terminou
/// bem, reabre `exe` (o `nv-tuner.exe` instalado). Não pede UAC: o processo
/// já veio elevado do app.
pub fn instalar_e_esperar(msi: &Path, exe: &Path, pasta: &Path) -> Result<(), String> {
    if msi.parent() != Some(pasta)
        || msi
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("msi"))
    {
        return Err("MSI fora da pasta de atualização".into());
    }
    if !exe.is_absolute()
        || exe
            .file_name()
            .is_none_or(|n| !n.eq_ignore_ascii_case("nv-tuner.exe"))
    {
        return Err("executável inválido".into());
    }
    let msiexec =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join(r"System32\msiexec.exe");
    let codigo = Command::new(msiexec)
        .arg("/i")
        .arg(msi)
        .args(["/passive", "/norestart"])
        .status()
        .ok()
        .and_then(|s| s.code());
    if reabrir_antiga(codigo) {
        Command::new(exe)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("reabrir: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    const SID: &str = "S-1-5-21-1383179129-2683758908-3373041327-1001";

    #[test]
    fn sid_de_usuario_e_aceito() {
        assert!(sid_valido(SID));
    }

    #[test]
    fn sid_de_servico_ou_estranho_e_recusado() {
        for s in [
            "",
            "S-1-5-18",
            "S-1-5-19",
            "S-1-5-20",
            "S-1-5-21-",
            "S-1-5-21--1",
            "S-1-5-21-1 2",
            "S-1-5-21-1;calc",
            "S-1-5-21-1\"",
            "S-1-5-21-<1>",
            "S-1-5-21-12345678901",
        ] {
            assert!(!sid_valido(s), "{s:?}");
        }
    }

    #[test]
    fn xml_da_tarefa_abre_elevado_sem_limite_de_tempo() {
        let x = xml_tarefa(SID, Path::new(r"C:\Program Files\nv-tuner\nv-tuner.exe"));
        for trecho in [
            "<LogonType>InteractiveToken</LogonType>",
            "<RunLevel>HighestAvailable</RunLevel>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<Priority>4</Priority>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            &format!("<UserId>{SID}</UserId>"),
            r"<Command>C:\Program Files\nv-tuner\nv-tuner.exe</Command>",
            r"<WorkingDirectory>C:\Program Files\nv-tuner</WorkingDirectory>",
        ] {
            assert!(x.contains(trecho), "falta {trecho}");
        }
        assert!(!x.contains("<Triggers>"));
        assert!(!x.contains("<Arguments>"));
    }

    #[test]
    fn caminho_com_simbolos_sai_escapado() {
        let x = xml_tarefa(SID, Path::new(r"C:\Prog & <Ação>\nv-tuner.exe"));
        assert!(x.contains(r"<Command>C:\Prog &amp; &lt;Ação&gt;\nv-tuner.exe</Command>"));
    }

    #[test]
    fn so_sucesso_dispensa_reabrir() {
        for c in [0, 1641, 3010] {
            assert!(!reabrir_antiga(Some(c)), "{c}");
        }
        for c in [1602, 1603, 1618, -1] {
            assert!(reabrir_antiga(Some(c)), "{c}");
        }
        assert!(reabrir_antiga(None));
    }

    #[test]
    fn msi_fora_da_pasta_e_recusado() {
        let pasta = Path::new(r"C:\ProgramData\nv-tuner\atualizacao");
        let exe = Path::new(r"C:\Program Files\nv-tuner\nv-tuner.exe");
        assert!(instalar_e_esperar(Path::new(r"C:\Temp\x.msi"), exe, pasta).is_err());
        assert!(instalar_e_esperar(&pasta.join("x.exe"), exe, pasta).is_err());
    }

    #[test]
    fn exe_que_nao_e_o_nv_tuner_e_recusado() {
        let pasta = Path::new(r"C:\ProgramData\nv-tuner\atualizacao");
        let msi = pasta.join("nv-tuner-9.9.9-x64.msi");
        assert!(
            instalar_e_esperar(&msi, Path::new(r"C:\Windows\System32\cmd.exe"), pasta).is_err()
        );
        assert!(instalar_e_esperar(&msi, Path::new("nv-tuner.exe"), pasta).is_err());
    }
}

//! Tarefas do Agendador registradas pelo `schtasks` a partir de um XML: a
//! `nv-tuner`, que roda o `--aplicar`, e o que ela divide com a de uso único
//! de [`crate::atualizacao::abrir`].

use std::ffi::OsStr;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A tarefa que roda o `--aplicar`. O MSI a apaga na desinstalação por este
/// nome (`NomeTarefa` no `nv-tuner.wxs`).
pub const NOME_TAREFA: &str = "nv-tuner";

/// XML temporário, ao lado do executável. O `nv-tuner.wxs` remove uma sobra
/// dele na desinstalação.
const ARQUIVO_XML: &str = "nv-tuner-tarefa.xml";

/// Driver NVIDIA instalado: o Plug and Play registra o evento 20003 (serviço
/// adicionado ao dispositivo) com o serviço `nvlddmkm`.
const EVENTO_DRIVER: &str = r#"<QueryList><Query Id="0" Path="System"><Select Path="System">*[System[Provider[@Name='Microsoft-Windows-UserPnp'] and EventID=20003]] and *[UserData[*[ServiceName='nvlddmkm']]]</Select></Query></QueryList>"#;

/// Processo de console sem janela piscando.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn escapar_xml(s: &str) -> String {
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

/// Roda o `schtasks` do System32. A saída não é desviada: chamado pelo MSI, o
/// que ele escreve vai para o log da instalação.
pub(crate) fn schtasks(args: &[&OsStr]) -> bool {
    let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join(r"System32\schtasks.exe");
    Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

/// Grava num arquivo novo (nunca por cima de um já existente), em UTF-16 LE com
/// BOM, como o `schtasks /XML` espera.
fn gravar_novo(arquivo: &Path, xml: &str) -> std::io::Result<()> {
    let bytes: Vec<u8> = std::iter::once(0xFEFF_u16)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(arquivo)?
        .write_all(&bytes)
}

/// Registra a tarefa `nome` com o `xml`, por cima de outra de mesmo nome. O
/// `arquivo` por onde o XML passa é apagado no fim, com erro ou sem.
pub(crate) fn registrar(nome: &str, xml: &str, arquivo: &Path) -> Result<(), String> {
    // Sobra de uma vez que não terminou.
    let _ = std::fs::remove_file(arquivo);
    let feito = gravar_novo(arquivo, xml)
        .map_err(|e| format!("XML da tarefa: {e}"))
        .and_then(|()| {
            schtasks(&[
                "/Create".as_ref(),
                "/TN".as_ref(),
                nome.as_ref(),
                "/XML".as_ref(),
                arquivo.as_os_str(),
                "/F".as_ref(),
            ])
            .then_some(())
            .ok_or_else(|| format!("o schtasks não registrou a tarefa {nome}"))
        });
    let _ = std::fs::remove_file(arquivo);
    feito
}

/// XML da tarefa `nv-tuner`: `exe --aplicar` como SYSTEM (`S-1-5-18`) no logon
/// de qualquer usuário e três minutos depois de instalar um driver NVIDIA (o
/// instalador ainda está mexendo no driver quando o evento sai), também na
/// bateria. O argumento continua `--aplicar`: uma versão antiga, restaurada por
/// rollback, funciona com a mesma tarefa.
pub fn xml(exe: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>FrameTune: aplica os ajustes no logon e depois de instalar um driver NVIDIA.</Description></RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
    <EventTrigger>
      <Enabled>true</Enabled>
      <Subscription>{filtro}</Subscription>
      <Delay>PT3M</Delay>
    </EventTrigger>
  </Triggers>
  <Principals>
    <Principal id="Sistema">
      <UserId>S-1-5-18</UserId>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
  </Settings>
  <Actions Context="Sistema">
    <Exec>
      <Command>&quot;{exe}&quot;</Command>
      <Arguments>--aplicar</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        filtro = escapar_xml(EVENTO_DRIVER),
        exe = escapar_xml(&exe.to_string_lossy()),
    )
}

/// Modo `--criar-tarefa`, chamado pelo MSI: registra (ou troca) a tarefa
/// `nv-tuner` para este executável.
pub fn criar() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("executável atual: {e}"))?;
    // A tarefa roda como SYSTEM, então ninguém sem privilégio pode trocar o XML
    // antes de o schtasks lê-lo: ele fica ao lado do executável (Program
    // Files). Não em %ProgramData%, cuja ACL própria pode ainda não estar
    // aplicada na primeira instalação.
    registrar(NOME_TAREFA, &xml(&exe), &exe.with_file_name(ARQUIVO_XML))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn xml_tem_o_que_protege_a_tarefa() {
        let x = xml(Path::new(r"C:\Program Files\nv-tuner\nv-tuner.exe"));
        for trecho in [
            "<LogonTrigger>",
            "<EventTrigger>",
            "<Delay>PT3M</Delay>",
            "<Subscription>&lt;QueryList&gt;&lt;Query Id=&quot;0&quot; Path=&quot;System&quot;&gt;",
            "Provider[@Name=&apos;Microsoft-Windows-UserPnp&apos;] and EventID=20003",
            "*[UserData[*[ServiceName=&apos;nvlddmkm&apos;]]]&lt;/Select&gt;",
            "<UserId>S-1-5-18</UserId>",
            "<RunLevel>HighestAvailable</RunLevel>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<Arguments>--aplicar</Arguments>",
        ] {
            assert!(x.contains(trecho), "{trecho}");
        }
    }

    #[test]
    fn caminho_com_simbolos_sai_escapado() {
        let x = xml(Path::new(r"C:\Prog & <Ação>\nv-tuner.exe"));
        assert!(
            x.contains(r"<Command>&quot;C:\Prog &amp; &lt;Ação&gt;\nv-tuner.exe&quot;</Command>")
        );
    }
}

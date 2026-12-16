//! Opções de boot (BCD) da entrada em uso, `{current}`, pelo `bcdedit`
//! ([`Boot`]). Só os elementos de [`ElementoBcd`] são mexidos.
//!
//! A saída do `bcdedit` vem no idioma do Windows. Os nomes dos elementos não
//! são traduzidos; os valores são ("Yes", "Sim"). Só um valor reconhecido como
//! "sim" conta: o que não der para entender fica como está.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Elementos do BCD que o app apaga quando estão em "sim".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementoBcd {
    /// Força o relógio de plataforma (HPET).
    UsePlatformClock,
    /// Força o tick de uma fonte de plataforma.
    UsePlatformTick,
    /// Desliga o tick dinâmico.
    DisableDynamicTick,
}

impl ElementoBcd {
    /// Nome no `bcdedit`.
    pub const fn nome(self) -> &'static str {
        match self {
            Self::UsePlatformClock => "useplatformclock",
            Self::UsePlatformTick => "useplatformtick",
            Self::DisableDynamicTick => "disabledynamictick",
        }
    }
}

/// Acesso às opções de boot da entrada `{current}`.
pub trait Boot {
    /// A saída de `bcdedit /enum {current}`.
    fn enumerar(&self) -> Result<String, String>;
    /// Cria o elemento com o valor "yes".
    fn ligar(&mut self, elemento: ElementoBcd) -> Result<(), String>;
    /// Apaga o elemento (volta ao padrão).
    fn apagar(&mut self, elemento: ElementoBcd) -> Result<(), String>;
}

/// Elementos (nome em minúsculas → valor) da saída de `bcdedit /enum` de uma
/// entrada. Erro se a saída não for a de uma entrada de boot: assim um
/// elemento ausente não se confunde com uma leitura que falhou.
pub fn elementos(saida: &str) -> Result<BTreeMap<String, String>, String> {
    let mut linhas = saida.lines().map(str::trim_end);
    // Antes do traço vem o título da entrada, traduzido.
    if !linhas.any(|l| l.len() >= 3 && l.bytes().all(|b| b == b'-')) {
        return Err("bcdedit: saída sem a entrada de boot".into());
    }
    let mapa: BTreeMap<String, String> = linhas
        .take_while(|l| !l.is_empty())
        // Linha recuada continua o elemento de cima (listas).
        .filter(|l| !l.starts_with(char::is_whitespace))
        .filter_map(|l| l.split_once(char::is_whitespace))
        .map(|(n, v)| (n.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    if !mapa.contains_key("path") {
        return Err("bcdedit: saída sem a entrada de boot".into());
    }
    Ok(mapa)
}

/// O valor de um elemento booleano é "sim"? O `bcdedit` o traduz.
pub fn sim(valor: &str) -> bool {
    ["yes", "sim", "si", "oui", "ja"]
        .iter()
        .any(|s| valor.eq_ignore_ascii_case(s))
}

/// [`Boot`] real: o `bcdedit` da pasta do sistema, na entrada em uso. Exige
/// administrador.
pub struct BootReal;

/// A entrada em que o `bcdedit` mexe. O app só usa a [`EntradaBcd::em_uso`];
/// o teste real, uma de um BCD temporário.
pub(super) struct EntradaBcd<'a> {
    /// Arquivo do `/store`; `None` = o BCD do sistema.
    pub(super) store: Option<&'a Path>,
    pub(super) id: &'a str,
}

impl EntradaBcd<'_> {
    const fn em_uso() -> Self {
        Self {
            store: None,
            id: "{current}",
        }
    }

    /// Argumentos do `bcdedit` para um comando nesta entrada.
    fn args(&self, comando: &str, resto: &[&str]) -> Result<Vec<OsString>, String> {
        let mut args: Vec<OsString> = Vec::new();
        if let Some(store) = self.store {
            if store.as_os_str().is_empty() {
                return Err("bcdedit: caminho do store vazio".into());
            }
            args.extend(["/store".into(), store.into()]);
        }
        args.extend([comando, self.id].iter().chain(resto).map(OsString::from));
        Ok(args)
    }
}

/// Para o teste real montar o BCD temporário.
#[cfg(test)]
pub(super) use real::rodar as rodar_bcdedit;

mod real {
    use std::ffi::OsStr;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;

    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    use super::*;

    /// Caminho do `bcdedit` sem depender de variável de ambiente nem do PATH
    /// (o app roda elevado).
    fn bcdedit() -> Result<PathBuf, String> {
        let mut pasta = [0u16; 260];
        // SAFETY: `pasta` é gravável e o tamanho passado é o dela.
        let n = unsafe { GetSystemDirectoryW(pasta.as_mut_ptr(), pasta.len() as u32) };
        match pasta.get(..n as usize) {
            Some(p) if n > 0 => Ok(PathBuf::from(String::from_utf16_lossy(p)).join("bcdedit.exe")),
            _ => Err("pasta do sistema indisponível".into()),
        }
    }

    pub(crate) fn rodar(args: &[impl AsRef<OsStr>]) -> Result<String, String> {
        let s = Command::new(bcdedit()?)
            .args(args)
            // Sem janela de console piscando sobre a do app.
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("bcdedit: {e}"))?;
        let saida = String::from_utf8_lossy(&s.stdout).into_owned();
        if s.status.success() {
            Ok(saida)
        } else {
            Err(format!("bcdedit falhou ({}): {}", s.status, saida.trim()))
        }
    }

    impl Boot for EntradaBcd<'_> {
        fn enumerar(&self) -> Result<String, String> {
            rodar(&self.args("/enum", &[])?)
        }

        fn ligar(&mut self, e: ElementoBcd) -> Result<(), String> {
            rodar(&self.args("/set", &[e.nome(), "yes"])?).map(drop)
        }

        fn apagar(&mut self, e: ElementoBcd) -> Result<(), String> {
            rodar(&self.args("/deletevalue", &[e.nome()])?).map(drop)
        }
    }

    impl Boot for BootReal {
        fn enumerar(&self) -> Result<String, String> {
            EntradaBcd::em_uso().enumerar()
        }

        fn ligar(&mut self, e: ElementoBcd) -> Result<(), String> {
            EntradaBcd::em_uso().ligar(e)
        }

        fn apagar(&mut self, e: ElementoBcd) -> Result<(), String> {
            EntradaBcd::em_uso().apagar(e)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const PT: &str = "\r\nCarregador de Inicialização do Windows\r\n\
        --------------------------------------\r\n\
        identificador           {current}\r\n\
        device                  partition=C:\r\n\
        path                    \\WINDOWS\\system32\\winload.efi\r\n\
        description             Windows 11\r\n\
        inherit                 {bootloadersettings}\r\n\
        useplatformclock        Sim\r\n\
        disabledynamictick      Não\r\n";
    const EN: &str = "\r\nWindows Boot Loader\r\n\
        -------------------\r\n\
        identifier              {current}\r\n\
        path                    \\WINDOWS\\system32\\winload.efi\r\n\
        badmemorylist           0x1\r\n\
        \x20                       0x2\r\n\
        useplatformtick         Yes\r\n\
        disabledynamictick      No\r\n";

    #[test]
    fn saida_em_portugues_e_em_ingles() {
        let pt = elementos(PT).unwrap();
        assert!(sim(&pt["useplatformclock"]));
        assert!(!sim(&pt["disabledynamictick"]));
        assert!(!pt.contains_key("useplatformtick"));
        let en = elementos(EN).unwrap();
        assert!(sim(&en["useplatformtick"]));
        assert!(!sim(&en["disabledynamictick"]));
        assert!(!en.contains_key("useplatformclock"));
        // Valor de outro idioma que o app não reconhece não conta.
        assert!(!sim("はい"));
    }

    #[test]
    fn saida_que_nao_e_uma_entrada_e_erro() {
        for s in [
            "",
            "O acesso foi negado.\r\n",
            "Título\r\n------\r\nidentificador {bootmgr}\r\n",
        ] {
            assert!(elementos(s).is_err(), "{s:?}");
        }
    }

    #[test]
    fn argumentos_do_bcdedit() {
        let args = |e: EntradaBcd, comando, resto: &[&str]| {
            e.args(comando, resto).map(|a| {
                a.into_iter()
                    .map(|x| x.into_string().unwrap())
                    .collect::<Vec<_>>()
            })
        };
        // O app: a entrada em uso, sem `/store`.
        let em_uso = args(EntradaBcd::em_uso(), "/set", &["useplatformclock", "yes"]);
        let esperado = ["/set", "{current}", "useplatformclock", "yes"];
        assert_eq!(
            em_uso,
            Ok::<Vec<String>, _>(esperado.map(String::from).into())
        );
        let noutro = |store| EntradaBcd {
            store: Some(Path::new(store)),
            id: "{1}",
        };
        let esperado = ["/store", r"C:\a b\bcd", "/enum", "{1}"];
        assert_eq!(
            args(noutro(r"C:\a b\bcd"), "/enum", &[]),
            Ok(esperado.map(String::from).into())
        );
        // Caminho vazio nunca vira um comando no BCD do sistema.
        assert!(args(noutro(""), "/enum", &[]).is_err());
    }

    #[test]
    #[ignore = "lê o BCD desta máquina (precisa de administrador)"]
    fn le_esta_maquina() {
        println!("{:?}", BootReal.enumerar().and_then(|s| elementos(&s)));
    }
}

//! `--sozinho`: um comando só, e a campanha reinicia o PC e continua até o
//! fim (descoberta, confirmação se algo melhorar, volta ao original).
//!
//! Antes de cada reinício há uma contagem que dá para cancelar; depois dele,
//! uma tarefa de logon continua ([`xml_tarefa`]). Ela usa a sessão de quem
//! entrou no Windows: o kit não guarda senha nem liga login automático, e
//! quem roda digita a senha ou o PIN quando o Windows pedir.
//!
//! **Nunca um laço de reinícios.** Cada logon gasta o pedido que o trouxe
//! ([`Pedidos::pedido`]), no disco, antes de medir. Um boot que o kit não
//! pediu (queda de energia, tela azul, modo de segurança, janela fechada no
//! meio) não encontra pedido, e a campanha para. O pedido também vence
//! ([`PRAZO_S`]): barrado agora, não vale para um reinício de dias depois. Há
//! ainda um teto ([`FOLGA`]).
//!
//! **Parar é voltar.** Qualquer erro, Ctrl+C ou `nvt-medir voltar` devolve o
//! registro ao original e tira a tarefa, e nada mais reinicia sozinho: o
//! último reinício, que faz o original valer, fica com quem roda
//! ([`parar`]).
//!
//! A tarefa que sobrar (o `voltar.reg` importado à mão, por exemplo) sai no
//! logon seguinte; se nem o executável existir mais, ela vence em
//! [`VALIDADE_S`].

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nvt_ambiente::sistema::Sistema;
use nvt_ambiente::{IdBoot, Raiz, gravar_bytes};
use serde::{Deserialize, Serialize};

use super::{
    Alvo, Andamento, Etapa, LIMITE_S, Pc, PcReal, conferir_administrador, desligadas, espera, ler,
    minutos_por_boot, preparar, proximo, raiz_campanhas, seguir, vez,
};
use crate::ambiente::{self, interrupcao};
use crate::auto;

/// Reinícios além dos necessários: um logon que demorou demais pede outro
/// boot, e só.
pub(super) const FOLGA: usize = 3;
/// Segundos para cancelar antes de cada reinício.
const CONTAGEM_S: u64 = 30;
/// Se o PC não reiniciar neste tempo, algum programa segurou.
const REINICIAR_S: u64 = 120;
/// Entre o pedido e o começo do boot que ele trouxe: [`REINICIAR_S`] e folga
/// para o Windows fechar e a placa-mãe ligar.
pub(super) const PRAZO_S: u64 = 5 * 60;
/// A tarefa esquecida vence sozinha: uma semana.
const VALIDADE_S: u64 = 7 * 24 * 3600;
const TAREFA: &str = "nvt-medir-reinicio";

/// Os reinícios que o kit pediu nesta campanha.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pedidos {
    feitos: usize,
    /// O último; o logon seguinte o gasta.
    pedido: Option<Pedido>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Pedido {
    /// [`IdBoot::id`] do boot em que o kit pediu.
    boot: u32,
    /// Hora do pedido, em segundos desde 1970.
    hora_s: u64,
}

impl Pedido {
    /// Foi este pedido que trouxe o boot de agora? A hora é a do começo do
    /// boot, e não a do logon, que pode demorar.
    fn conferir(&self, boot: IdBoot, agora_s: u64) -> Result<(), String> {
        if boot.id != self.boot.wrapping_add(1) {
            return Err(NAO_PEDIU.into());
        }
        let comeco = agora_s.saturating_sub(boot.ligado_ms / 1000);
        // Para os dois lados: um relógio que andou para trás também não prova
        // o prazo.
        if comeco.abs_diff(self.hora_s) > PRAZO_S {
            return Err(format!(
                "o reinício pedido não aconteceu em até {} min (algum programa o segurou, ou o relógio do Windows mudou)",
                PRAZO_S / 60
            ));
        }
        Ok(())
    }
}

const NAO_PEDIU: &str = "o PC reiniciou, ou a sessão acabou, sem o kit pedir (queda de energia, tela azul, janela fechada ou outro programa)";

/// O PC, a tarefa de logon e quem está na frente dele.
pub(super) trait PcSozinho: Pc {
    /// Cria a tarefa que continua a campanha em cada logon.
    fn criar_tarefa(&mut self) -> Result<(), String>;
    /// Falso = ela não existia.
    fn remover_tarefa(&mut self) -> Result<bool, String>;
    /// Desfaz o que uma medição cortada tiver deixado (regras e preparo).
    fn desfazer_ambiente(&mut self) -> Result<(), String>;
    /// A contagem antes de um reinício; erro = cancelada.
    fn contagem(&mut self, texto: &str) -> Result<(), String>;
    /// Reinicia o PC; erro = ele não reiniciou.
    fn pedir_reinicio(&mut self) -> Result<(), String>;
    /// Hora do Windows, em segundos desde 1970.
    fn agora_s(&self) -> u64;
}

/// O que um comando ou um logon deixou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Fim {
    /// O PC vai reiniciar e a tarefa continua.
    Reiniciando,
    /// Campanha inteira, com o original conferido e sem tarefa; com avisos.
    Acabou(PathBuf, Vec<String>),
    /// Não havia campanha para continuar: a tarefa só se removeu.
    Sobra,
}

/// Confere tudo, cria a tarefa, grava o primeiro lado e reinicia.
pub(super) fn iniciar_com<P: PcSozinho>(
    pc: &mut P,
    raiz: &Path,
    id: String,
    alvo: &Alvo,
    semente: u64,
) -> Result<Fim, String> {
    // Um erro daqui não mexeu no PC, nem na tarefa de uma campanha já aberta.
    let pedidos = Some(Pedidos::default());
    let c = preparar(pc, raiz, id, alvo, semente, pedidos)?;
    pc.criar_tarefa()
        .and_then(|()| seguir(pc, raiz, c))
        .and_then(|_| reiniciar(pc, raiz))
        .map_err(|e| parar(pc, raiz, &e))
}

/// Um logon: continua a campanha de onde o reinício a deixou.
pub(super) fn continuar_com<P: PcSozinho>(pc: &mut P, raiz: &Path) -> Result<Fim, String> {
    match ler(raiz) {
        Ok(Some(c)) if c.sozinho.is_some() => logon(pc, raiz, c).map_err(|e| parar(pc, raiz, &e)),
        Ok(_) => pc.remover_tarefa().map(|_| Fim::Sobra),
        Err(e) => Err(format!("{e}\n{}", sem_tarefa(pc.remover_tarefa()))),
    }
}

fn logon<P: PcSozinho>(pc: &mut P, raiz: &Path, mut c: super::Campanha) -> Result<Fim, String> {
    let voltando = matches!(c.etapa, Etapa::Voltando(_));
    let pedido = c.sozinho.as_mut().and_then(|s| s.pedido.take());
    // Daqui em diante, se o PC cair, o próximo logon para em vez de repetir.
    c.gravar(raiz)?;
    if vez::parada_pedida(raiz) {
        return Err("parada pedida pelo `nvt-medir voltar`".into());
    }
    let boot = pc.boot()?;
    // Na volta tanto faz quem reiniciou: só falta conferir o original.
    if !voltando {
        pedido.ok_or(NAO_PEDIU)?.conferir(boot, pc.agora_s())?;
    }
    match espera(boot.ligado_ms) {
        // Também antes de conferir: logo depois do logon a tela, o driver e o
        // WMI podem ainda não responder.
        Ok(d) => pc.esperar(d)?,
        Err(_) if voltando => {}
        Err(e) => {
            println!("{e}");
            return reiniciar(pc, raiz);
        }
    }
    match proximo(pc, raiz)? {
        Andamento::Voltou(aviso) => {
            let mut avisos: Vec<String> = aviso.into_iter().collect();
            let tarefa = pc.remover_tarefa();
            if tarefa.is_err() {
                avisos.push(sem_tarefa(tarefa));
            }
            Ok(Fim::Acabou(c.pasta(raiz), avisos))
        }
        Andamento::Reiniciar if voltando => Err(
            "o estado original não voltou a valer neste boot: outro programa mexeu no registro, ou falta reiniciar".into(),
        ),
        Andamento::Reiniciar => reiniciar(pc, raiz),
    }
}

/// Conta, deixa o pedido no disco e reinicia.
fn reiniciar<P: PcSozinho>(pc: &mut P, raiz: &Path) -> Result<Fim, String> {
    let mut c = ler(raiz)?.ok_or("nenhuma campanha em andamento")?;
    let boots = c.agenda.len();
    let quando = if matches!(c.etapa, Etapa::Voltando(_)) {
        "o último, para voltar ao original".to_owned()
    } else {
        format!("para medir o boot {} de {boots}", c.feitos + 1)
    };
    // Um por boot da agenda (que a confirmação aumenta) e um para voltar.
    let teto = boots + 1 + FOLGA;
    let s = c.sozinho.get_or_insert_default();
    if s.feitos >= teto {
        return Err(format!(
            "o teto de {teto} reinícios desta campanha acabou antes dela"
        ));
    }
    s.feitos += 1;
    pc.contagem(&format!(
        "reinício {}, {quando}. Na volta, entre no Windows em até {} min e não use o PC",
        s.feitos,
        LIMITE_S / 60
    ))?;
    s.pedido = Some(Pedido {
        boot: pc.boot()?.id,
        hora_s: pc.agora_s(),
    });
    c.gravar(raiz)?;
    pc.pedir_reinicio()?;
    Ok(Fim::Reiniciando)
}

/// O que [`voltar_com`] conseguiu, cada parte por si.
pub(super) struct Volta {
    /// Como em [`super::voltar_com`].
    pub campanha: Result<Option<Andamento>, String>,
    /// Havia tarefa?
    pub tarefa: Result<bool, String>,
}

/// O registro de volta ao original e a tarefa fora; uma falha numa não impede
/// a outra.
pub(super) fn voltar_com<P: PcSozinho>(pc: &mut P, raiz: &Path) -> Volta {
    // Antes de tudo, o pedido: se o PC cair no meio da volta, o próximo logon
    // termina de voltar em vez de medir.
    let pedido_fora = match ler(raiz) {
        Ok(Some(mut c)) if c.sozinho.as_ref().is_some_and(|s| s.pedido.is_some()) => {
            c.sozinho = Some(Pedidos::default());
            c.gravar(raiz)
        }
        _ => Ok(()),
    };
    let campanha = super::voltar_com(pc, raiz).and_then(|a| pedido_fora.map(|()| a));
    let tarefa = pc.remover_tarefa();
    vez::limpar(raiz);
    Volta { campanha, tarefa }
}

/// Como a tarefa ficou depois de uma tentativa de tirá-la.
fn sem_tarefa(r: Result<bool, String>) -> String {
    match r {
        Ok(_) => "a tarefa de logon saiu: nada mais reinicia sozinho".into(),
        Err(e) => format!(
            "a tarefa de logon “{TAREFA}” não saiu ({e}): ela não reinicia mais nada e tenta se remover no próximo logon"
        ),
    }
}

/// Para a campanha e devolve tudo; o texto diz por quê e como o PC ficou.
fn parar<P: PcSozinho>(pc: &mut P, raiz: &Path, motivo: &str) -> String {
    let mut t = vec![format!("a campanha parou: {motivo}")];
    if let Err(e) = pc.desfazer_ambiente() {
        t.push(format!(
            "ATENÇÃO: as regras da medição não saíram: {e}. Rode `nvt-medir voltar`"
        ));
    }
    let Volta { campanha, tarefa } = voltar_com(pc, raiz);
    t.push(sem_tarefa(tarefa));
    match campanha {
        Ok(Some(Andamento::Voltou(None)) | None) => {
            t.push("o PC está como antes da campanha".into());
        }
        Ok(Some(Andamento::Voltou(Some(aviso)))) => t.push(format!("ATENÇÃO: {aviso}")),
        Ok(Some(Andamento::Reiniciar)) => {
            t.push("o registro já voltou ao original, mas só vale depois de reiniciar: reinicie (Reiniciar, não Desligar) e rode `nvt-medir voltar` para conferir".into());
            if let (Ok(Some(c)), Ok(agora)) = (ler(raiz), pc.efetivo()) {
                let v = desligadas(&c.original, &agora);
                if !v.is_empty() {
                    t.push(format!(
                        "ATENÇÃO: até reiniciar, a proteção segue desligada neste PC ({})",
                        v.join(", ")
                    ));
                }
            }
        }
        Err(e) => t.push(format!(
            "ATENÇÃO: o registro não voltou ao original: {e}. Rode `nvt-medir voltar` num terminal de administrador"
        )),
    }
    t.join("\n")
}

// ── O PC de verdade ─────────────────────────────────────────────────────────

/// `reinicio iniciar … --sozinho` e `reinicio confirmar … --sozinho`.
pub(super) fn iniciar(
    pc: &mut PcReal,
    raiz: &Path,
    id: String,
    alvo: &Alvo,
    semente: u64,
) -> Result<(), String> {
    interrupcao::conferir()?;
    vez::vigiar(raiz);
    let boots = (alvo.candidatos.len() + 1) * crate::auto::BLOCOS as usize;
    let dobro = match alvo.descoberta {
        Some(_) => "",
        None => ", ou perto do dobro se algo melhorar e for preciso confirmar",
    };
    println!(
        "a campanha vai sozinha até o fim: até {} reinícios e ~{:.0} min medindo{dobro}\n\
         agora: salve e feche os seus programas\n\
         a cada reinício: entre no Windows (senha ou PIN, se ele pedir) e não use o PC\n\
         para parar: Ctrl+C na janela da campanha, ou `nvt-medir voltar` num terminal de administrador",
        boots + 1,
        minutos_por_boot() * boots as f64
    );
    iniciar_com(pc, raiz, id, alvo, semente).map(|_| ())
}

/// `reinicio continuar --sozinho`: o que a tarefa roda em cada logon. A janela
/// fica aberta no fim, com o resultado.
pub(super) fn continuar() -> Result<(), String> {
    interrupcao::instalar();
    println!("campanha com reinício do nvt-medir: NÃO USE O PC até ela acabar. Ctrl+C para tudo\n");
    let raiz = raiz_campanhas();
    // Solta a vez antes do Enter: um `voltar` em outra janela não fica preso.
    let r = conferir_administrador()
        .and_then(|()| vez::pegar(&raiz))
        .and_then(|_vez| {
            vez::vigiar(&raiz);
            continuar_com(&mut PcReal::novo(), &raiz)
        });
    match r {
        Ok(Fim::Reiniciando) => return Ok(()),
        Ok(Fim::Sobra) => {
            println!("nenhuma campanha para continuar: a tarefa de logon saiu");
            return Ok(());
        }
        Ok(Fim::Acabou(pasta, avisos)) => {
            let relatorio = pasta.join("relatorio.txt");
            match std::fs::read_to_string(&relatorio) {
                Ok(t) => println!("{t}\nACABOU. Relatório em {}", relatorio.display()),
                // Parou antes do fim, e a tarefa não tinha saído.
                Err(_) => println!("a campanha tinha parado antes do fim: sem relatório"),
            }
            if avisos.is_empty() {
                println!("o PC está como antes e a tarefa de logon saiu");
            }
            for a in avisos {
                println!("ATENÇÃO: {a}");
            }
        }
        Err(e) => eprintln!("\n{e}"),
    }
    println!("\nPode usar o PC. Enter fecha esta janela.");
    let _ = std::io::stdin().read_line(&mut String::new());
    Ok(())
}

impl PcSozinho for PcReal {
    fn criar_tarefa(&mut self) -> Result<(), String> {
        let sid = conta_que_entra(self.sistema())?;
        let exe = std::env::current_exe().map_err(|e| format!("executável do kit: {e}"))?;
        // UTF-16 LE com BOM, como o `schtasks /XML` espera.
        let xml: Vec<u8> = std::iter::once(0xFEFF_u16)
            .chain(xml_tarefa(&sid, &exe, self.agora_s() + VALIDADE_S).encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let arquivo = raiz_campanhas().join("tarefa.xml");
        gravar_bytes(&arquivo, &xml)?;
        let caminho = arquivo.to_string_lossy();
        let r = schtasks(&["/Create", "/TN", TAREFA, "/XML", &caminho, "/F"]);
        let _ = std::fs::remove_file(&arquivo);
        r.map_err(|e| format!("tarefa de logon não criada: {e}"))
    }

    fn remover_tarefa(&mut self) -> Result<bool, String> {
        match schtasks(&["/Delete", "/TN", TAREFA, "/F"]) {
            Ok(()) => Ok(true),
            // Existe e não saiu?
            Err(e) if schtasks(&["/Query", "/TN", TAREFA]).is_ok() => Err(e),
            Err(_) => Ok(false),
        }
    }

    fn desfazer_ambiente(&mut self) -> Result<(), String> {
        ambiente::desfazer().map(|_| ())
    }

    fn contagem(&mut self, texto: &str) -> Result<(), String> {
        println!("\n{texto}");
        for falta in (1..=CONTAGEM_S).rev() {
            print!("\r  o PC reinicia em {falta:>2} s. Ctrl+C cancela e volta ao original ");
            let _ = std::io::stdout().flush();
            for _ in 0..4 {
                interrupcao::conferir()?;
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        println!();
        interrupcao::conferir()
    }

    /// Sem `/g`, que poderia entrar na conta sozinho, e sem `/f`, que fecharia
    /// à força um programa com trabalho aberto. Se der certo, o Windows
    /// encerra este processo no meio da espera.
    fn pedir_reinicio(&mut self) -> Result<(), String> {
        rodar("shutdown.exe", &["/r", "/t", "0"])?;
        let inicio = Instant::now();
        while inicio.elapsed() < Duration::from_secs(REINICIAR_S) {
            interrupcao::conferir()?;
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!(
            "o PC não reiniciou em {REINICIAR_S} s: algum programa aberto segurou"
        ))
    }

    fn agora_s(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}

/// Roda um programa do Windows pelo caminho completo, sem mostrar a saída.
fn rodar(programa: &str, args: &[&str]) -> Result<String, String> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let s = Command::new(Path::new(&windows).join("System32").join(programa))
        .args(args)
        .output()
        .map_err(|e| format!("{programa}: {e}"))?;
    if s.status.success() {
        Ok(String::from_utf8_lossy(&s.stdout).into_owned())
    } else {
        let erro = String::from_utf8_lossy(&s.stderr);
        Err(format!("{programa}: {} ({})", erro.trim(), s.status))
    }
}

fn schtasks(args: &[&str]) -> Result<(), String> {
    rodar("schtasks.exe", args).map(|_| ())
}

/// SID da conta deste processo, se for ela que entra no Windows. Um terminal
/// elevado com a senha de outra conta criaria uma tarefa que nunca dispara.
fn conta_que_entra<S: Sistema>(s: &S) -> Result<String, String> {
    const LOGON: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI";
    let csv = rodar("whoami.exe", &["/user", "/fo", "csv", "/nh"])?;
    let sid = csv.trim().rsplit(',').next().unwrap_or_default();
    let sid = sid.trim_matches('"').to_owned();
    match s.ler_texto(Raiz::Hklm, LOGON, "LastLoggedOnUserSID")? {
        Some(x) if x == sid && sid.starts_with("S-1-") => Ok(sid),
        _ => Err("o terminal de administrador está com outra conta, e não com a que entrou no Windows: a campanha não continuaria depois do reinício".into()),
    }
}

fn escapar_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Tarefa de logon desta conta, elevada, na sessão que ela abriu: nenhuma
/// senha guardada. Sem limite de tempo e com prioridade normal (o padrão das
/// tarefas é abaixo do normal, e os simuladores herdariam).
pub(super) fn xml_tarefa(sid: &str, exe: &Path, vence: u64) -> String {
    let [ano, mes, dia, h, min, s] = auto::data_utc(vence);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Continua a campanha com reinício do nvt-medir. Temporária: sai sozinha no fim. Para parar: nvt-medir voltar.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <EndBoundary>{ano:04}-{mes:02}-{dia:02}T{h:02}:{min:02}:{s:02}Z</EndBoundary>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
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
    <DeleteExpiredTaskAfter>PT0S</DeleteExpiredTaskAfter>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Usuario">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>reinicio continuar --sozinho</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        sid = escapar_xml(sid),
        exe = escapar_xml(&exe.to_string_lossy()),
    )
}

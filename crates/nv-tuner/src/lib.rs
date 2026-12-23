//! FrameTune: um app só que ajusta o perfil do driver NVIDIA.
//!
//! - [`nucleo`]: regras, catálogo de settings e avaliador (puro, sem E/S).
//! - [`deteccao`]: GPU, jogos instalados e fatos de cada jogo (somente leitura).
//! - [`motor`]: plano contra o driver, gravação conferida e Desfazer tudo.
//! - [`atualizacao`]: versão nova, procurada ao abrir o app.
//! - [`tarefa`]: a tarefa agendada que roda o `--aplicar`.
//! - [`exclusao`]: a janela e o `--aplicar` não mexem no estado juntos.

pub mod app;
pub mod atualizacao;
pub mod deteccao;
pub mod exclusao;
pub mod motor;
pub mod nucleo;
pub mod tarefa;

/// Texto em UTF-16 terminado em zero, como as APIs do Windows pedem.
pub fn largo(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Versão do app e hora UTC atual, para os registros (`0.6.0 2026-12-02 13:45:00Z`).
pub fn versao_e_hora() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (dias, resto) = (s / 86_400, s % 86_400);
    // Data civil a partir dos dias desde 1970 (algoritmo de H. Hinnant).
    let z = dias as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{} {ano:04}-{mes:02}-{dia:02} {:02}:{:02}:{:02}Z",
        env!("CARGO_PKG_VERSION"),
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

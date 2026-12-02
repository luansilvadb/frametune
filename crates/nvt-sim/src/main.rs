//! `nvt-sim`: simulador 3D determinístico em DirectX 11 para o kit de medição.
//!
//! Roda sempre a mesma cena pelo mesmo tempo, sem limite de FPS e sem V-Sync
//! (flip model com tearing, como um jogo em tela cheia). A cena depende só do
//! tempo, não do FPS: duas execuções desenham o mesmo percurso. A latência é
//! medida pelo PresentMon do início do quadro na CPU até a tela, sem depender
//! de mouse (entrada sintética não é atribuída de forma confiável).
//!
//! Fases (cada uma um terço da duração):
//! 1. pesada e estável (muitas amostras de textura por pixel);
//! 2. leve e estável (FPS alto, CPU e fila de frames em evidência);
//! 3. alternando pesada/leve a cada segundo (clocks e energia em evidência).
//!
//! Os pixel shaders são `--variantes` cópias únicas, criadas no início; o
//! tempo de criação (`inicio_ms`) mostra o efeito do shader cache do driver.
//! O DXBC fica em cache próprio (`--cache`), para o tempo medido ser só o do
//! driver, não o do compilador HLSL.
//!
//! ```text
//! nvt-sim [--segundos 60] [--variantes 256] [--janela] [--cache local/sim-cache]
//! ```
//!
//! No fim, imprime uma linha JSON com o resumo.

mod d3d;

use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
};

struct Opcoes {
    segundos: f32,
    variantes: u32,
    janela: bool,
    cache: String,
}

fn opcoes() -> Result<Opcoes, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let valor = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let num = |n: &str, padrao: u32| -> Result<u32, String> {
        valor(n).map_or(Ok(padrao), |v| {
            v.parse()
                .map_err(|_| format!("{n} precisa ser um número inteiro"))
        })
    };
    Ok(Opcoes {
        segundos: num("--segundos", 60)?.max(1) as f32,
        variantes: num("--variantes", 256)?.clamp(1, 4096),
        janela: args.iter().any(|a| a == "--janela"),
        cache: valor("--cache").unwrap_or_else(|| "local/sim-cache".into()),
    })
}

/// Amostras de textura por pixel no instante `t` (a carga da GPU).
fn carga(t: f32, duracao: f32) -> f32 {
    const PESADA: f32 = 24.0;
    const LEVE: f32 = 2.0;
    match (t / duracao * 3.0) as u32 {
        0 => PESADA,
        1 => LEVE,
        _ => {
            if (t as u32) % 2 == 0 {
                PESADA
            } else {
                LEVE
            }
        }
    }
}

fn main() {
    let o = match opcoes() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("erro: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = rodar(&o) {
        eprintln!("erro: {e}");
        std::process::exit(1);
    }
}

fn rodar(o: &Opcoes) -> Result<(), String> {
    let janela = d3d::criar_janela(o.janela)?;
    let mut r = d3d::Render::novo(janela.hwnd, janela.largura, janela.altura)?;

    let inicio = Instant::now();
    r.criar_shaders(o.variantes, &o.cache)?;
    r.aquecer()?;
    let inicio_ms = inicio.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    let mut frames: u64 = 0;
    // Amostras (uma por segundo) de a janela estar em primeiro plano.
    let mut amostras_frente = (0u32, 0u32);
    let mut proxima_amostra = t0;
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` é uma MSG válida; mensagens só da própria thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let t = t0.elapsed().as_secs_f32();
        if t >= o.segundos {
            break;
        }
        let agora = Instant::now();
        if agora >= proxima_amostra {
            amostras_frente.1 += 1;
            if d3d::em_primeiro_plano(janela.hwnd) {
                amostras_frente.0 += 1;
            } else {
                d3d::trazer_para_frente(janela.hwnd, !o.janela);
            }
            proxima_amostra = agora + Duration::from_secs(1);
        }
        r.quadro(t, carga(t, o.segundos))?;
        frames += 1;
    }
    println!(
        "{{\"inicio_ms\":{inicio_ms:.1},\"frames\":{frames},\"segundos\":{},\"largura\":{},\"altura\":{},\"variantes\":{},\"tearing\":{},\"primeiro_plano\":{:.2}}}",
        o.segundos,
        janela.largura,
        janela.altura,
        o.variantes,
        r.tearing(),
        f64::from(amostras_frente.0) / f64::from(amostras_frente.1.max(1))
    );
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fases_da_carga() {
        assert_eq!(carga(1.0, 60.0), 24.0);
        assert_eq!(carga(25.0, 60.0), 2.0);
        assert_eq!(carga(40.5, 60.0), 24.0);
        assert_eq!(carga(41.5, 60.0), 2.0);
    }
}

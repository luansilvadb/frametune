//! `nvt-sim`: simulador 3D determinístico para o kit de medição, em
//! Direct3D 11, Direct3D 12 ou Vulkan, com a mesma cena nas três APIs.
//!
//! Roda sempre a mesma cena pelo mesmo tempo, sem limite de FPS e sem V-Sync
//! (apresentação com tearing, como um jogo em tela cheia). A cena depende só
//! do tempo, não do FPS: duas execuções desenham o mesmo percurso. A latência
//! é medida pelo PresentMon do início do quadro na CPU até a tela, sem
//! depender de mouse (entrada sintética não é atribuída de forma confiável).
//!
//! Fases (cada uma um quarto da duração; veja [`comum::carga`]):
//! 1. pesada e estável (muitas amostras de textura por pixel);
//! 2. leve e estável (FPS alto, CPU e fila de frames em evidência);
//! 3. presa na CPU (milhares de draw calls pequenas: custo do driver);
//! 4. alternando pesada/leve a cada segundo (clocks e energia em evidência).
//!
//! Os pixel shaders são `--variantes` cópias únicas, criadas no início; o
//! tempo de criação (`inicio_ms`) mostra o efeito do shader cache do driver.
//! O código intermediário (DXBC ou SPIR-V) fica em cache próprio (`--cache`),
//! para o tempo medido ser só o do driver, não o do compilador.
//!
//! ```text
//! nvt-sim [--api dx11|dx12|vulkan] [--segundos 60] [--variantes 256] [--janela]
//!         [--cache local/sim-cache] [--ciclo S] [--aquecer S] [--quadros arquivo] [--legado]
//! ```
//!
//! - `--ciclo S`: as quatro fases se repetem a cada `S` segundos (padrão: a
//!   duração inteira, uma fase por quarto). Com ciclo curto, uma sessão curta
//!   cobre todas as fases na mesma proporção.
//! - `--aquecer S`: desenha a carga pesada por `S` segundos antes do t0, fora
//!   da medição (clocks e temperatura no regime).
//! - `--quadros arquivo`: grava, por quadro, o QPC do início do quadro (logo
//!   depois do Present anterior) e o da leitura da entrada. O kit junta isso
//!   com o PresentMon para calcular a latência da entrada até a tela.
//! - `--legado` (só dx11): swap chain no modelo antigo (blt), como um jogo
//!   DX11 antigo.
//!
//! No fim, imprime uma linha JSON com o resumo, incluindo `pid`, `qpc_freq`,
//! `qpc_t0` e `qpc_fim` (a janela medida, em QPC), o nome do exe, a classe de
//! prioridade do processo e se o Windows deu recursos de jogo (Game Mode).

mod comum;
mod d3d11;
mod d3d12;
#[cfg(test)]
mod equivalencia;
mod hlsl;
mod janela;
mod vulkan;

use std::io::Write;
use std::time::{Duration, Instant};

use windows::Win32::Gaming::HasExpandedResources;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetPriorityClass};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
};

use comum::Render;

/// APIs aceitas em `--api`.
const APIS: [&str; 3] = ["dx11", "dx12", "vulkan"];

struct Opcoes {
    api: String,
    segundos: f32,
    variantes: u32,
    janela: bool,
    cache: String,
    ciclo: f32,
    aquecer: f32,
    quadros: Option<String>,
    legado: bool,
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
    let api = valor("--api").unwrap_or_else(|| "dx11".into());
    if !APIS.contains(&api.as_str()) {
        return Err(format!("--api precisa ser {}", APIS.join(", ")));
    }
    let real = |n: &str| -> Result<Option<f32>, String> {
        valor(n)
            .map(|v| {
                v.parse::<f32>()
                    .ok()
                    .filter(|x| x.is_finite() && *x >= 0.0)
                    .ok_or_else(|| format!("{n} precisa ser um número de segundos"))
            })
            .transpose()
    };
    let legado = args.iter().any(|a| a == "--legado");
    if legado && api != "dx11" {
        return Err("--legado só vale com --api dx11".into());
    }
    let segundos = num("--segundos", 60)?.max(1) as f32;
    Ok(Opcoes {
        api,
        segundos,
        variantes: num("--variantes", 256)?.clamp(1, 4096),
        janela: args.iter().any(|a| a == "--janela"),
        cache: valor("--cache").unwrap_or_else(|| "local/sim-cache".into()),
        ciclo: real("--ciclo")?.filter(|c| *c > 0.0).unwrap_or(segundos),
        aquecer: real("--aquecer")?.unwrap_or(0.0),
        quadros: valor("--quadros"),
        legado,
    })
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
    let janela = janela::criar_janela(o.janela)?;
    let (hwnd, l, a) = (janela.hwnd, janela.largura, janela.altura);
    let mut r: Box<dyn Render> = match o.api.as_str() {
        "dx12" => Box::new(d3d12::D3d12::novo(hwnd, l, a)?),
        "vulkan" => Box::new(vulkan::Vulkan::novo(hwnd, l, a)?),
        _ => Box::new(d3d11::D3d11::novo(hwnd, l, a, o.legado)?),
    };

    let inicio = Instant::now();
    r.criar_shaders(o.variantes, &o.cache)?;
    r.aquecer()?;
    let inicio_ms = inicio.elapsed().as_secs_f64() * 1000.0;

    // Aquecimento fora da medição: mesma janela e mesmo dispositivo.
    if o.aquecer > 0.0 {
        let fim = Instant::now() + Duration::from_secs_f32(o.aquecer);
        while Instant::now() < fim {
            if !bombear_mensagens() {
                return Ok(());
            }
            r.quadro(0.0, comum::AQUECIMENTO)?;
        }
    }

    // Um registro por quadro: (início do quadro, leitura da entrada), em QPC.
    // Pré-alocado para não alocar durante a medição.
    let mut quadros: Vec<(i64, i64)> = Vec::with_capacity(if o.quadros.is_some() {
        (o.segundos * 8000.0) as usize
    } else {
        0
    });
    let qpc_t0 = qpc();
    let t0 = Instant::now();
    let mut frames: u64 = 0;
    // Amostras (uma por segundo) de a janela estar em primeiro plano.
    let mut amostras_frente = (0u32, 0u32);
    let mut proxima_amostra = t0;
    let qpc_fim = loop {
        let inicio_quadro = qpc();
        // A entrada do quadro é lida aqui, como num jogo sem Reflex: as
        // mensagens pendentes (raw input) e o estado da simulação.
        if !bombear_mensagens() {
            return Ok(());
        }
        let amostra = qpc();
        let t = t0.elapsed().as_secs_f32();
        if t >= o.segundos {
            break inicio_quadro;
        }
        let agora = Instant::now();
        if agora >= proxima_amostra {
            amostras_frente.1 += 1;
            if janela::em_primeiro_plano(hwnd) {
                amostras_frente.0 += 1;
            } else {
                janela::trazer_para_frente(hwnd, !o.janela);
            }
            proxima_amostra = agora + Duration::from_secs(1);
        }
        r.quadro(t, comum::carga(t, o.ciclo))?;
        if o.quadros.is_some() && quadros.len() < quadros.capacity() {
            quadros.push((inicio_quadro, amostra));
        }
        frames += 1;
    };
    if let Some(arquivo) = &o.quadros {
        gravar_quadros(arquivo, &quadros)?;
    }
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    // SAFETY: consultas sem argumentos sobre o próprio processo.
    let (pid, prioridade, recursos) = unsafe {
        (
            GetCurrentProcessId(),
            GetPriorityClass(GetCurrentProcess()),
            HasExpandedResources().map(|b| b.as_bool()).ok(),
        )
    };
    println!(
        "{{\"api\":\"{}\",\"inicio_ms\":{inicio_ms:.1},\"frames\":{frames},\"segundos\":{},\"largura\":{l},\"altura\":{a},\"variantes\":{},\"tearing\":{},\"primeiro_plano\":{:.2},\"ciclo\":{},\"aquecer\":{},\"legado\":{},\"pid\":{pid},\"exe\":\"{}\",\"prioridade\":{prioridade},\"recursos_jogo\":{},\"qpc_freq\":{},\"qpc_t0\":{qpc_t0},\"qpc_fim\":{qpc_fim}}}",
        o.api,
        o.segundos,
        o.variantes,
        r.tearing(),
        f64::from(amostras_frente.0) / f64::from(amostras_frente.1.max(1)),
        o.ciclo,
        o.aquecer,
        o.legado,
        exe.replace('\\', "\\\\").replace('"', "\\\""),
        recursos.map_or("null".to_string(), |b| b.to_string()),
        qpc_freq(),
    );
    Ok(())
}

/// Processa as mensagens pendentes da janela. `false` quando a janela fechou.
fn bombear_mensagens() -> bool {
    let mut msg = MSG::default();
    // SAFETY: `msg` é uma MSG válida; mensagens só da própria thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

fn qpc() -> i64 {
    let mut v = 0i64;
    // SAFETY: ponteiro para um i64 vivo.
    let _ = unsafe { QueryPerformanceCounter(&mut v) };
    v
}

fn qpc_freq() -> i64 {
    let mut v = 0i64;
    // SAFETY: ponteiro para um i64 vivo.
    let _ = unsafe { QueryPerformanceFrequency(&mut v) };
    v
}

/// Grava os quadros como texto: `inicio,amostra` em QPC, um por linha.
fn gravar_quadros(arquivo: &str, quadros: &[(i64, i64)]) -> Result<(), String> {
    let f = std::fs::File::create(arquivo).map_err(|e| format!("{arquivo}: {e}"))?;
    let mut w = std::io::BufWriter::new(f);
    for (inicio, amostra) in quadros {
        writeln!(w, "{inicio},{amostra}").map_err(|e| format!("{arquivo}: {e}"))?;
    }
    w.flush().map_err(|e| format!("{arquivo}: {e}"))
}

//! Janela, dispositivo Direct3D 11, shaders, texturas e o desenho de cada quadro.

use std::ffi::CString;
use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
    D3D_SHADER_MACRO, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_PRESENT_ALLOW_TEARING, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGIFactory5, IDXGISwapChain1,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCSTR, w};

const FONTE: &str = include_str!("cena.hlsl");
/// Chão + prédios.
const INSTANCIAS: u32 = 1 + 200 * 100;
const TEXTURA: u32 = 1024;
const CAMADAS: u32 = 4;

fn erro(contexto: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

pub struct Janela {
    pub hwnd: HWND,
    pub largura: u32,
    pub altura: u32,
}

extern "system" fn proc_janela(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: chamadas Win32 com os argumentos recebidos do próprio Windows.
    unsafe {
        match msg {
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            // Consome a entrada como um jogo (raw input), para o Windows e o
            // PresentMon associarem o movimento ao quadro seguinte.
            WM_INPUT => {
                let mut tamanho = 0u32;
                let cab = std::mem::size_of::<RAWINPUTHEADER>() as u32;
                let h = HRAWINPUT(lp.0 as *mut _);
                GetRawInputData(h, RID_INPUT, None, &mut tamanho, cab);
                let mut buf = vec![0u8; tamanho as usize];
                GetRawInputData(
                    h,
                    RID_INPUT,
                    Some(buf.as_mut_ptr() as *mut _),
                    &mut tamanho,
                    cab,
                );
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Janela sem borda do tamanho da tela (ou 1280×720 com `janela`).
pub fn criar_janela(janela: bool) -> Result<Janela, String> {
    // SAFETY: registro e criação de janela com estruturas preenchidas aqui.
    unsafe {
        let instancia = GetModuleHandleW(None).map_err(erro("GetModuleHandleW"))?;
        let classe = WNDCLASSW {
            lpfnWndProc: Some(proc_janela),
            hInstance: instancia.into(),
            lpszClassName: w!("nvt-sim"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&classe);
        let (estilo, x, y, largura, altura) = if janela {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            };
            let _ = AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, false);
            (
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
            )
        } else {
            (
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            )
        };
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("nvt-sim"),
            w!("nvt-sim"),
            estilo,
            x,
            y,
            largura,
            altura,
            None,
            None,
            instancia,
            None,
        )
        .map_err(erro("CreateWindowExW"))?;
        trazer_para_frente(hwnd, !janela);
        let mut cliente = RECT::default();
        GetClientRect(hwnd, &mut cliente).map_err(erro("GetClientRect"))?;
        // Mouse (página 1, uso 2) em raw input, como nos jogos.
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        RegisterRawInputDevices(&[mouse], std::mem::size_of::<RAWINPUTDEVICE>() as u32)
            .map_err(erro("RegisterRawInputDevices"))?;
        // Cursor no centro da janela.
        let mut centro = windows::Win32::Foundation::POINT {
            x: (cliente.right - cliente.left) / 2,
            y: (cliente.bottom - cliente.top) / 2,
        };
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut centro);
        let _ = SetCursorPos(centro.x, centro.y);
        Ok(Janela {
            hwnd,
            largura: (cliente.right - cliente.left).max(1) as u32,
            altura: (cliente.bottom - cliente.top).max(1) as u32,
        })
    }
}

/// Põe a janela em primeiro plano. Sem isso o Windows compõe a imagem (sem
/// flip independente nem tearing) e a entrada não é atribuída a ela.
///
/// O Windows só deixa um processo tomar o foco se ele recebeu a última
/// entrada: um toque sintético na tecla Alt cumpre essa condição.
pub fn trazer_para_frente(hwnd: HWND, tela_cheia: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        SetFocus, VK_MENU,
    };
    let tecla = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_MENU,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: janela criada por esta thread; INPUTs válidos.
    unsafe {
        SendInput(
            &[tecla(KEYBD_EVENT_FLAGS(0)), tecla(KEYEVENTF_KEYUP)],
            std::mem::size_of::<INPUT>() as i32,
        );
        if tela_cheia {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                SWP_SHOWWINDOW,
            );
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
}

/// A janela está em primeiro plano?
pub fn em_primeiro_plano(hwnd: HWND) -> bool {
    // SAFETY: só lê o handle da janela em primeiro plano.
    unsafe { GetForegroundWindow() == hwnd }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Quadro {
    vp: [[f32; 4]; 4],
    p: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Lote {
    lote: [u32; 4],
}

pub struct Render {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    rtv: ID3D11RenderTargetView,
    dsv: ID3D11DepthStencilView,
    cb_quadro: ID3D11Buffer,
    cb_lote: ID3D11Buffer,
    vs: Option<ID3D11VertexShader>,
    ps: Vec<ID3D11PixelShader>,
    srv: ID3D11ShaderResourceView,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
    profundidade: ID3D11DepthStencilState,
    largura: u32,
    altura: u32,
    tearing: bool,
}

fn buffer_constante(device: &ID3D11Device, tamanho: u32) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: tamanho,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut b = None;
    // SAFETY: descrição válida, sem dados iniciais.
    unsafe { device.CreateBuffer(&desc, None, Some(&mut b)) }.map_err(erro("CreateBuffer"))?;
    b.ok_or_else(|| "CreateBuffer sem buffer".into())
}

impl Render {
    pub fn novo(hwnd: HWND, largura: u32, altura: u32) -> Result<Self, String> {
        // SAFETY: chamadas D3D11/DXGI com descrições preenchidas aqui e
        // interfaces vivas durante a chamada.
        unsafe {
            let mut device = None;
            let mut ctx = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )
            .map_err(erro("D3D11CreateDevice"))?;
            let device: ID3D11Device = device.ok_or("sem dispositivo D3D11")?;
            let ctx = ctx.ok_or("sem contexto D3D11")?;
            let fabrica: IDXGIFactory2 = device
                .cast::<IDXGIDevice>()
                .and_then(|d| d.GetAdapter())
                .and_then(|a| a.GetParent())
                .map_err(erro("fábrica DXGI"))?;
            let tearing = fabrica.cast::<IDXGIFactory5>().is_ok_and(|f5| {
                let mut permitido = windows::Win32::Foundation::BOOL(0);
                f5.CheckFeatureSupport(
                    DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                    &mut permitido as *mut _ as *mut _,
                    std::mem::size_of_val(&permitido) as u32,
                )
                .is_ok()
                    && permitido.as_bool()
            });
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: largura,
                Height: altura,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                Flags: if tearing {
                    DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32
                } else {
                    0
                },
                ..Default::default()
            };
            let swap = fabrica
                .CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)
                .map_err(erro("CreateSwapChainForHwnd"))?;
            let fundo: ID3D11Texture2D = swap.GetBuffer(0).map_err(erro("GetBuffer"))?;
            let mut rtv = None;
            device
                .CreateRenderTargetView(&fundo, None, Some(&mut rtv))
                .map_err(erro("CreateRenderTargetView"))?;

            let desc_prof = D3D11_TEXTURE2D_DESC {
                Width: largura,
                Height: altura,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_D32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_DEPTH_STENCIL.0 as u32,
                ..Default::default()
            };
            let mut tex_prof = None;
            device
                .CreateTexture2D(&desc_prof, None, Some(&mut tex_prof))
                .map_err(erro("textura de profundidade"))?;
            let mut dsv = None;
            device
                .CreateDepthStencilView(
                    &tex_prof.ok_or("sem textura de profundidade")?,
                    None,
                    Some(&mut dsv),
                )
                .map_err(erro("CreateDepthStencilView"))?;

            let mut raster = None;
            device
                .CreateRasterizerState(
                    &D3D11_RASTERIZER_DESC {
                        FillMode: D3D11_FILL_SOLID,
                        CullMode: D3D11_CULL_NONE,
                        DepthClipEnable: true.into(),
                        ..Default::default()
                    },
                    Some(&mut raster),
                )
                .map_err(erro("CreateRasterizerState"))?;
            let mut profundidade = None;
            device
                .CreateDepthStencilState(
                    &D3D11_DEPTH_STENCIL_DESC {
                        DepthEnable: true.into(),
                        DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ALL,
                        DepthFunc: D3D11_COMPARISON_LESS,
                        ..Default::default()
                    },
                    Some(&mut profundidade),
                )
                .map_err(erro("CreateDepthStencilState"))?;
            let mut sampler = None;
            device
                .CreateSamplerState(
                    &D3D11_SAMPLER_DESC {
                        Filter: D3D11_FILTER_ANISOTROPIC,
                        AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
                        AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
                        AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
                        MaxAnisotropy: 16,
                        ComparisonFunc: D3D11_COMPARISON_NEVER,
                        MaxLOD: f32::MAX,
                        ..Default::default()
                    },
                    Some(&mut sampler),
                )
                .map_err(erro("CreateSamplerState"))?;
            let srv = criar_texturas(&device)?;
            Ok(Self {
                cb_quadro: buffer_constante(&device, std::mem::size_of::<Quadro>() as u32)?,
                cb_lote: buffer_constante(&device, std::mem::size_of::<Lote>() as u32)?,
                device,
                ctx,
                swap,
                rtv: rtv.ok_or("sem render target")?,
                dsv: dsv.ok_or("sem depth view")?,
                vs: None,
                ps: Vec::new(),
                srv,
                sampler: sampler.ok_or("sem sampler")?,
                raster: raster.ok_or("sem rasterizer")?,
                profundidade: profundidade.ok_or("sem depth state")?,
                largura,
                altura,
                tearing,
            })
        }
    }

    pub fn tearing(&self) -> bool {
        self.tearing
    }

    /// Cria o vertex shader e `variantes` pixel shaders únicos. O DXBC vem do
    /// cache próprio (`pasta`); só a criação no driver entra no tempo medido
    /// pelo chamador.
    pub fn criar_shaders(&mut self, variantes: u32, pasta: &str) -> Result<(), String> {
        let vs = dxbc(pasta, "vs", "vs_5_0", 0)?;
        let mut v = None;
        // SAFETY: bytecode DXBC válido vindo do compilador.
        unsafe { self.device.CreateVertexShader(&vs, None, Some(&mut v)) }
            .map_err(erro("CreateVertexShader"))?;
        self.vs = v;
        self.ps.clear();
        for i in 0..variantes {
            let b = dxbc(pasta, "ps", "ps_5_0", i)?;
            let mut p = None;
            // SAFETY: idem.
            unsafe { self.device.CreatePixelShader(&b, None, Some(&mut p)) }
                .map_err(erro("CreatePixelShader"))?;
            self.ps.push(p.ok_or("sem pixel shader")?);
        }
        Ok(())
    }

    /// Desenha um quadro com todas as variantes e espera a GPU terminar: o
    /// driver termina de compilar cada shader no primeiro uso.
    pub fn aquecer(&mut self) -> Result<(), String> {
        self.quadro(0.0, 1.0)?;
        // SAFETY: consulta de evento criada e lida aqui.
        unsafe {
            let mut q = None;
            self.device
                .CreateQuery(
                    &D3D11_QUERY_DESC {
                        Query: D3D11_QUERY_EVENT,
                        MiscFlags: 0,
                    },
                    Some(&mut q),
                )
                .map_err(erro("CreateQuery"))?;
            let q = q.ok_or("sem consulta")?;
            self.ctx.End(&q);
            let mut pronto = windows::Win32::Foundation::BOOL(0);
            while !pronto.as_bool() {
                let _ = self.ctx.GetData(
                    &q,
                    Some(&mut pronto as *mut _ as *mut _),
                    std::mem::size_of_val(&pronto) as u32,
                    0,
                );
            }
        }
        Ok(())
    }

    /// Desenha e apresenta um quadro no instante `t` com `amostras` por pixel.
    pub fn quadro(&mut self, t: f32, amostras: f32) -> Result<(), String> {
        let q = Quadro {
            vp: camera(t, self.largura as f32 / self.altura as f32),
            p: [t, amostras, 0.0, 0.0],
        };
        // SAFETY: recursos criados por este dispositivo; ponteiros de dados
        // apontam para valores vivos durante a chamada.
        unsafe {
            let ctx = &self.ctx;
            ctx.UpdateSubresource(&self.cb_quadro, 0, None, &q as *const _ as *const _, 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), &self.dsv);
            ctx.ClearRenderTargetView(&self.rtv, &[0.45, 0.6, 0.8, 1.0]);
            ctx.ClearDepthStencilView(&self.dsv, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.largura as f32,
                Height: self.altura as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            ctx.RSSetState(&self.raster);
            ctx.OMSetDepthStencilState(&self.profundidade, 0);
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(self.vs.as_ref(), None);
            ctx.VSSetConstantBuffers(
                0,
                Some(&[Some(self.cb_quadro.clone()), Some(self.cb_lote.clone())]),
            );
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb_quadro.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(self.srv.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let n = self.ps.len().max(1) as u32;
            let por_lote = INSTANCIAS.div_ceil(n);
            for (i, ps) in self.ps.iter().enumerate() {
                let primeira = i as u32 * por_lote;
                if primeira >= INSTANCIAS {
                    break;
                }
                let qtd = por_lote.min(INSTANCIAS - primeira);
                let l = Lote {
                    lote: [primeira, 0, 0, 0],
                };
                ctx.UpdateSubresource(&self.cb_lote, 0, None, &l as *const _ as *const _, 0, 0);
                ctx.PSSetShader(ps, None);
                ctx.DrawInstanced(36, qtd, 0, 0);
            }
            let (intervalo, flags) = if self.tearing {
                (0, DXGI_PRESENT_ALLOW_TEARING)
            } else {
                (0, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0))
            };
            self.swap
                .Present(intervalo, flags)
                .ok()
                .map_err(erro("Present"))?;
        }
        Ok(())
    }
}

/// DXBC de um shader, do cache em disco ou compilado agora.
fn dxbc(pasta: &str, entrada: &str, alvo: &str, variante: u32) -> Result<Vec<u8>, String> {
    let chave = fnv1a(format!("{FONTE}|{entrada}|{alvo}|{variante}").as_bytes());
    let caminho = Path::new(pasta).join(format!("{chave:016x}.dxbc"));
    if let Ok(b) = std::fs::read(&caminho) {
        return Ok(b);
    }
    let nome = CString::new("VARIANTE").expect("sem zero");
    let valor = CString::new(variante.to_string()).expect("sem zero");
    let macros = [
        D3D_SHADER_MACRO {
            Name: PCSTR(nome.as_ptr() as *const u8),
            Definition: PCSTR(valor.as_ptr() as *const u8),
        },
        D3D_SHADER_MACRO::default(),
    ];
    let entrada_c = CString::new(entrada).expect("sem zero");
    let alvo_c = CString::new(alvo).expect("sem zero");
    let mut codigo: Option<ID3DBlob> = None;
    let mut erros: Option<ID3DBlob> = None;
    // SAFETY: fonte e strings terminadas em zero vivas durante a chamada.
    let r = unsafe {
        D3DCompile(
            FONTE.as_ptr() as *const _,
            FONTE.len(),
            PCSTR::null(),
            Some(macros.as_ptr()),
            None,
            PCSTR(entrada_c.as_ptr() as *const u8),
            PCSTR(alvo_c.as_ptr() as *const u8),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut codigo,
            Some(&mut erros),
        )
    };
    if let Err(e) = r {
        let msg = erros
            .map(|b| blob(&b))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        return Err(format!("compilar {entrada}: {e} {msg}"));
    }
    let b = blob(&codigo.ok_or("compilador sem código")?);
    let _ = std::fs::create_dir_all(pasta);
    let _ = std::fs::write(&caminho, &b);
    Ok(b)
}

fn blob(b: &ID3DBlob) -> Vec<u8> {
    // SAFETY: ponteiro e tamanho do próprio blob, vivo durante a cópia.
    unsafe {
        std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()
    }
}

fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Quatro camadas 1024×1024 procedurais com a cadeia de mips completa.
fn criar_texturas(device: &ID3D11Device) -> Result<ID3D11ShaderResourceView, String> {
    let mips = TEXTURA.ilog2() + 1;
    let mut niveis: Vec<Vec<u8>> = Vec::new();
    for camada in 0..CAMADAS {
        let mut base = vec![0u8; (TEXTURA * TEXTURA * 4) as usize];
        for y in 0..TEXTURA {
            for x in 0..TEXTURA {
                let xadrez = ((x / (16 << camada)) + (y / (16 << camada))) % 2;
                let ruido =
                    (fnv1a(&[(x & 0xff) as u8, (y & 0xff) as u8, camada as u8]) & 0x3f) as u8;
                let i = ((y * TEXTURA + x) * 4) as usize;
                let v = if xadrez == 0 { 40 } else { 200 } + ruido;
                base[i] = v;
                base[i + 1] = v.wrapping_add((camada * 30) as u8);
                base[i + 2] = 255 - v;
                base[i + 3] = 255;
            }
        }
        let mut atual = base;
        let mut lado = TEXTURA;
        for _ in 0..mips {
            niveis.push(atual.clone());
            if lado == 1 {
                break;
            }
            let novo_lado = lado / 2;
            let mut proximo = vec![0u8; (novo_lado * novo_lado * 4) as usize];
            for y in 0..novo_lado {
                for x in 0..novo_lado {
                    for c in 0..4 {
                        let p =
                            |xx: u32, yy: u32| atual[((yy * lado + xx) * 4 + c) as usize] as u32;
                        let s = p(2 * x, 2 * y)
                            + p(2 * x + 1, 2 * y)
                            + p(2 * x, 2 * y + 1)
                            + p(2 * x + 1, 2 * y + 1);
                        proximo[((y * novo_lado + x) * 4 + c) as usize] = (s / 4) as u8;
                    }
                }
            }
            atual = proximo;
            lado = novo_lado;
        }
    }
    let iniciais: Vec<D3D11_SUBRESOURCE_DATA> = niveis
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mip = i as u32 % mips;
            D3D11_SUBRESOURCE_DATA {
                pSysMem: n.as_ptr() as *const _,
                SysMemPitch: (TEXTURA >> mip).max(1) * 4,
                SysMemSlicePitch: 0,
            }
        })
        .collect();
    let desc = D3D11_TEXTURE2D_DESC {
        Width: TEXTURA,
        Height: TEXTURA,
        MipLevels: mips,
        ArraySize: CAMADAS,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    // SAFETY: um D3D11_SUBRESOURCE_DATA por (camada, mip), na ordem que o D3D
    // espera, apontando para `niveis`, vivo durante a chamada.
    unsafe {
        let mut tex = None;
        device
            .CreateTexture2D(&desc, Some(iniciais.as_ptr()), Some(&mut tex))
            .map_err(erro("CreateTexture2D"))?;
        let mut srv = None;
        device
            .CreateShaderResourceView(&tex.ok_or("sem textura")?, None, Some(&mut srv))
            .map_err(erro("CreateShaderResourceView"))?;
        srv.ok_or_else(|| "sem shader resource view".into())
    }
}

type Mat = [[f32; 4]; 4];

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [[0.0; 4]; 4];
    for (i, linha) in r.iter_mut().enumerate() {
        for (j, v) in linha.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cruz(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn ponto(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normal(a: [f32; 3]) -> [f32; 3] {
    let l = ponto(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Câmera no instante `t` (só depende do tempo): voo baixo sobre a cidade,
/// olhando à frente e um pouco para baixo. Matriz para `mul(vp, v)` com
/// `row_major` no HLSL; profundidade 0..1, mão esquerda.
pub fn camera(t: f32, aspecto: f32) -> Mat {
    let z = (t * 25.0) % 700.0;
    let olho = [(t * 0.1).sin() * 300.0, 6.0 + (t * 0.5).sin() * 3.0, z];
    let alvo = [
        olho[0] + (t * 0.1 + 0.3).sin() * 10.0,
        olho[1] - 3.0,
        z + 30.0,
    ];
    let f = normal(sub(alvo, olho));
    let s = normal(cruz([0.0, 1.0, 0.0], f));
    let u = cruz(f, s);
    let vista = [
        [s[0], s[1], s[2], -ponto(s, olho)],
        [u[0], u[1], u[2], -ponto(u, olho)],
        [f[0], f[1], f[2], -ponto(f, olho)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let (perto, longe) = (0.5, 3000.0);
    let fy = 1.0 / (60f32.to_radians() / 2.0).tan();
    let proj = [
        [fy / aspecto, 0.0, 0.0, 0.0],
        [0.0, fy, 0.0, 0.0],
        [
            0.0,
            0.0,
            longe / (longe - perto),
            -perto * longe / (longe - perto),
        ],
        [0.0, 0.0, 1.0, 0.0],
    ];
    mul(&proj, &vista)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn camera_so_depende_do_tempo() {
        assert_eq!(camera(12.5, 16.0 / 9.0), camera(12.5, 16.0 / 9.0));
        assert_ne!(camera(12.5, 16.0 / 9.0), camera(13.0, 16.0 / 9.0));
    }

    #[test]
    fn ponto_a_frente_fica_na_tela() {
        let m = camera(0.0, 16.0 / 9.0);
        // 30 unidades à frente da câmera no instante 0.
        let p = [0.0f32, 3.0, 30.0, 1.0];
        let c: Vec<f32> = (0..4)
            .map(|i| (0..4).map(|k| m[i][k] * p[k]).sum())
            .collect();
        let (x, y, z) = (c[0] / c[3], c[1] / c[3], c[2] / c[3]);
        assert!(x.abs() <= 1.0 && y.abs() <= 1.0 && (0.0..=1.0).contains(&z));
    }
}

//! Backend Direct3D 11: dispositivo, shaders, texturas e o desenho de cada quadro.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_PRESENT_ALLOW_TEARING, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGIFactory5, IDXGISwapChain1,
};
use windows::core::Interface;

use crate::comum::{self, CAMADAS, CEU, Carga, Quadro, TEXTURA};
use crate::hlsl::dxbc;

fn erro(contexto: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Lote {
    lote: [u32; 4],
}

pub struct D3d11 {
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

impl D3d11 {
    /// Com `legado`, a swap chain usa o modelo antigo (blt, `DISCARD`, um
    /// buffer, sem tearing), como um jogo DX11 antigo em janela ou sem borda:
    /// é o caso em que as otimizações do Windows para jogos em janela agem.
    pub fn novo(hwnd: HWND, largura: u32, altura: u32, legado: bool) -> Result<Self, String> {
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
            let tearing = !legado
                && fabrica.cast::<IDXGIFactory5>().is_ok_and(|f5| {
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
                BufferCount: if legado { 1 } else { 2 },
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: if legado {
                    DXGI_SWAP_EFFECT_DISCARD
                } else {
                    DXGI_SWAP_EFFECT_FLIP_DISCARD
                },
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
}

impl comum::Render for D3d11 {
    fn tearing(&self) -> bool {
        self.tearing
    }

    fn criar_shaders(&mut self, variantes: u32, pasta: &str) -> Result<(), String> {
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

    /// O driver termina de compilar cada shader no primeiro uso.
    fn aquecer(&mut self) -> Result<(), String> {
        self.quadro(
            0.0,
            Carga {
                amostras: 1.0,
                lotes: None,
            },
        )?;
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

    fn quadro(&mut self, t: f32, c: Carga) -> Result<(), String> {
        let q = Quadro::novo(t, c, self.largura, self.altura);
        // SAFETY: recursos criados por este dispositivo; ponteiros de dados
        // apontam para valores vivos durante a chamada.
        unsafe {
            let ctx = &self.ctx;
            ctx.UpdateSubresource(
                &self.cb_quadro,
                0,
                None,
                q.bytes().as_ptr() as *const _,
                0,
                0,
            );
            ctx.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), &self.dsv);
            ctx.ClearRenderTargetView(&self.rtv, &CEU);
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
            for (primeira, qtd, variante) in comum::lotes(c, self.ps.len() as u32) {
                let Some(ps) = self.ps.get(variante) else {
                    break;
                };
                let l = Lote {
                    lote: [primeira, 0, 0, 0],
                };
                ctx.UpdateSubresource(&self.cb_lote, 0, None, &l as *const _ as *const _, 0, 0);
                ctx.PSSetShader(ps, None);
                ctx.DrawInstanced(36, qtd, 0, 0);
            }
            let flags = if self.tearing {
                DXGI_PRESENT_ALLOW_TEARING
            } else {
                windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0)
            };
            self.swap.Present(0, flags).ok().map_err(erro("Present"))?;
        }
        Ok(())
    }
}

/// Quatro camadas 1024×1024 procedurais com a cadeia de mips completa.
fn criar_texturas(device: &ID3D11Device) -> Result<ID3D11ShaderResourceView, String> {
    let mips = comum::mips();
    let niveis = comum::texturas();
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

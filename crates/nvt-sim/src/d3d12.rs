//! Backend Direct3D 12: a mesma cena HLSL, com dois quadros em voo, como um
//! jogo DX12 sem Reflex.
//!
//! Raiz: `b0` (constantes do quadro, CBV na raiz), `b1` (primeira instância do
//! lote, 32 bits na raiz), `t0` (tabela com a textura) e `s0` (sampler
//! estático anisotrópico 16×). Cada variante de pixel shader é um PSO.

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_PRESENT, DXGI_PRESENT_ALLOW_TEARING,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter1, IDXGIFactory4,
    IDXGIFactory5, IDXGISwapChain3,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::Interface;

use crate::comum::{self, CAMADAS, CEU, Carga, Quadro, TEXTURA};
use crate::hlsl::{blob, dxbc};

/// Quadros em voo (e buffers da swap chain).
const QUADROS: usize = 2;
/// Cada slot de constantes ocupa 256 bytes (alinhamento de CBV).
const SLOT_CB: u64 = 256;

fn erro(contexto: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

pub struct D3d12 {
    device: ID3D12Device,
    fila: ID3D12CommandQueue,
    swap: IDXGISwapChain3,
    alocadores: [ID3D12CommandAllocator; QUADROS],
    lista: ID3D12GraphicsCommandList,
    alvos: [ID3D12Resource; QUADROS],
    heap_rtv: ID3D12DescriptorHeap,
    passo_rtv: usize,
    heap_dsv: ID3D12DescriptorHeap,
    _profundidade: ID3D12Resource,
    heap_srv: ID3D12DescriptorHeap,
    _textura: ID3D12Resource,
    raiz: ID3D12RootSignature,
    psos: Vec<ID3D12PipelineState>,
    constantes: ID3D12Resource,
    constantes_ptr: *mut u8,
    cerca: ID3D12Fence,
    valores: [u64; QUADROS],
    proximo_valor: u64,
    evento: HANDLE,
    largura: u32,
    altura: u32,
    tearing: bool,
}

fn heap(tipo: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: tipo,
        ..Default::default()
    }
}

fn desc_buffer(tamanho: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: tamanho,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

/// Transição de estado de um recurso (sem AddRef: o recurso vive mais que a
/// barreira).
fn transicao(
    r: &ID3D12Resource,
    antes: D3D12_RESOURCE_STATES,
    depois: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: cópia do ponteiro sem AddRef; ManuallyDrop evita o
                // Release, e `r` vive durante o uso da barreira.
                pResource: unsafe { std::mem::transmute_copy(r) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: antes,
                StateAfter: depois,
            }),
        },
    }
}

fn adaptador(fabrica: &IDXGIFactory4) -> Result<IDXGIAdapter1, String> {
    let mut primeiro = None;
    for i in 0.. {
        // SAFETY: enumeração até o fim (erro = sem mais adaptadores).
        let Ok(a) = (unsafe { fabrica.EnumAdapters1(i) }) else {
            break;
        };
        // SAFETY: `a` é válido.
        let Ok(d) = (unsafe { a.GetDesc1() }) else {
            continue;
        };
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        if d.VendorId == 0x10DE {
            return Ok(a);
        }
        primeiro.get_or_insert(a);
    }
    primeiro.ok_or_else(|| "nenhum adaptador DXGI de hardware".into())
}

impl D3d12 {
    pub fn novo(hwnd: HWND, largura: u32, altura: u32) -> Result<Self, String> {
        // SAFETY: chamadas D3D12/DXGI com descrições preenchidas aqui e
        // interfaces vivas durante cada chamada.
        unsafe {
            let fabrica: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(erro("CreateDXGIFactory2"))?;
            let adaptador = adaptador(&fabrica)?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adaptador, D3D_FEATURE_LEVEL_11_0, &mut device)
                .map_err(erro("D3D12CreateDevice"))?;
            let device = device.ok_or("sem dispositivo D3D12")?;
            let fila: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .map_err(erro("CreateCommandQueue"))?;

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
                BufferCount: QUADROS as u32,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                Flags: if tearing {
                    DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32
                } else {
                    0
                },
                ..Default::default()
            };
            let swap: IDXGISwapChain3 = fabrica
                .CreateSwapChainForHwnd(&fila, hwnd, &desc, None, None)
                .map_err(erro("CreateSwapChainForHwnd"))?
                .cast()
                .map_err(erro("IDXGISwapChain3"))?;

            // Render targets.
            let heap_rtv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: QUADROS as u32,
                    ..Default::default()
                })
                .map_err(erro("heap de RTV"))?;
            let passo_rtv =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            let inicio_rtv = heap_rtv.GetCPUDescriptorHandleForHeapStart();
            let mut alvos = Vec::with_capacity(QUADROS);
            for i in 0..QUADROS {
                let alvo: ID3D12Resource = swap.GetBuffer(i as u32).map_err(erro("GetBuffer"))?;
                device.CreateRenderTargetView(
                    &alvo,
                    None,
                    D3D12_CPU_DESCRIPTOR_HANDLE {
                        ptr: inicio_rtv.ptr + i * passo_rtv,
                    },
                );
                alvos.push(alvo);
            }

            // Profundidade.
            let heap_dsv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .map_err(erro("heap de DSV"))?;
            let mut profundidade: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &heap(D3D12_HEAP_TYPE_DEFAULT),
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: u64::from(largura),
                        Height: altura,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: DXGI_FORMAT_D32_FLOAT,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_DEPTH_WRITE,
                    Some(&D3D12_CLEAR_VALUE {
                        Format: DXGI_FORMAT_D32_FLOAT,
                        Anonymous: D3D12_CLEAR_VALUE_0 {
                            DepthStencil: D3D12_DEPTH_STENCIL_VALUE {
                                Depth: 1.0,
                                Stencil: 0,
                            },
                        },
                    }),
                    &mut profundidade,
                )
                .map_err(erro("textura de profundidade"))?;
            let profundidade = profundidade.ok_or("sem profundidade")?;
            device.CreateDepthStencilView(
                &profundidade,
                None,
                heap_dsv.GetCPUDescriptorHandleForHeapStart(),
            );

            // Assinatura raiz.
            let faixa = D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            };
            let parametros = [
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Descriptor: D3D12_ROOT_DESCRIPTOR {
                            ShaderRegister: 0,
                            RegisterSpace: 0,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 1,
                            RegisterSpace: 0,
                            Num32BitValues: 4,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                            NumDescriptorRanges: 1,
                            pDescriptorRanges: &faixa,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
            ];
            let sampler = D3D12_STATIC_SAMPLER_DESC {
                Filter: D3D12_FILTER_ANISOTROPIC,
                AddressU: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
                AddressV: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
                AddressW: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
                MipLODBias: 0.0,
                MaxAnisotropy: 16,
                ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
                BorderColor: D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ShaderRegister: 0,
                RegisterSpace: 0,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            };
            let desc_raiz = D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: parametros.len() as u32,
                pParameters: parametros.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            };
            let mut serializada: Option<ID3DBlob> = None;
            let mut erros: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(
                &desc_raiz,
                D3D_ROOT_SIGNATURE_VERSION_1,
                &mut serializada,
                Some(&mut erros),
            )
            .map_err(|e| {
                let m = erros
                    .map(|b| String::from_utf8_lossy(&blob(&b)).into_owned())
                    .unwrap_or_default();
                format!("assinatura raiz: {e} {m}")
            })?;
            let raiz: ID3D12RootSignature = device
                .CreateRootSignature(0, &blob(&serializada.ok_or("assinatura vazia")?))
                .map_err(erro("CreateRootSignature"))?;

            // Constantes do quadro: um slot por quadro em voo, sempre mapeado.
            let mut constantes: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &heap(D3D12_HEAP_TYPE_UPLOAD),
                    D3D12_HEAP_FLAG_NONE,
                    &desc_buffer(SLOT_CB * QUADROS as u64),
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                    None,
                    &mut constantes,
                )
                .map_err(erro("buffer de constantes"))?;
            let constantes = constantes.ok_or("sem buffer de constantes")?;
            let mut ptr = std::ptr::null_mut();
            constantes
                .Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut ptr))
                .map_err(erro("Map"))?;

            let alocadores: Vec<ID3D12CommandAllocator> = (0..QUADROS)
                .map(|_| device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT))
                .collect::<Result<_, _>>()
                .map_err(erro("CreateCommandAllocator"))?;
            let lista: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alocadores[0], None)
                .map_err(erro("CreateCommandList"))?;
            let cerca: ID3D12Fence = device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .map_err(erro("CreateFence"))?;
            let evento = CreateEventW(None, false, false, None).map_err(erro("CreateEventW"))?;

            // Textura: sobe pela lista (aberta) e espera a GPU.
            let heap_srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    ..Default::default()
                })
                .map_err(erro("heap de SRV"))?;
            let (textura, _envio) = criar_textura(&device, &lista, &heap_srv)?;
            lista.Close().map_err(erro("Close"))?;
            fila.ExecuteCommandLists(&[Some(lista.cast().map_err(erro("lista"))?)]);

            let mut r = Self {
                device,
                fila,
                swap,
                alocadores: alocadores
                    .try_into()
                    .map_err(|_| "alocadores".to_string())?,
                lista,
                alvos: alvos.try_into().map_err(|_| "alvos".to_string())?,
                heap_rtv,
                passo_rtv,
                heap_dsv,
                _profundidade: profundidade,
                heap_srv,
                _textura: textura,
                raiz,
                psos: Vec::new(),
                constantes,
                constantes_ptr: ptr as *mut u8,
                cerca,
                valores: [0; QUADROS],
                proximo_valor: 1,
                evento,
                largura,
                altura,
                tearing,
            };
            r.esperar_tudo()?;
            Ok(r)
        }
    }

    /// Sinaliza a fila e espera a GPU alcançar o sinal.
    fn esperar_tudo(&mut self) -> Result<(), String> {
        let v = self.proximo_valor;
        self.proximo_valor += 1;
        // SAFETY: fila, cerca e evento vivos.
        unsafe {
            self.fila.Signal(&self.cerca, v).map_err(erro("Signal"))?;
            self.esperar(v)
        }
    }

    /// Espera a cerca chegar a `v`.
    unsafe fn esperar(&self, v: u64) -> Result<(), String> {
        // SAFETY: cerca e evento vivos (chamador).
        unsafe {
            if self.cerca.GetCompletedValue() < v {
                self.cerca
                    .SetEventOnCompletion(v, self.evento)
                    .map_err(erro("SetEventOnCompletion"))?;
                WaitForSingleObject(self.evento, INFINITE);
            }
        }
        Ok(())
    }
}

impl Drop for D3d12 {
    fn drop(&mut self) {
        let _ = self.esperar_tudo();
        // SAFETY: o evento foi criado por nós e não é mais usado.
        unsafe {
            let _ = CloseHandle(self.evento);
        }
    }
}

impl comum::Render for D3d12 {
    fn tearing(&self) -> bool {
        self.tearing
    }

    fn criar_shaders(&mut self, variantes: u32, pasta: &str) -> Result<(), String> {
        let vs = dxbc(pasta, "vs", "vs_5_0", 0)?;
        self.psos.clear();
        for i in 0..variantes {
            let ps = dxbc(pasta, "ps", "ps_5_0", i)?;
            let mut blend = D3D12_BLEND_DESC::default();
            blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_ZERO,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_ZERO,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            };
            let mut formatos = [DXGI_FORMAT_UNKNOWN; 8];
            formatos[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                // SAFETY: cópia sem AddRef; `self.raiz` vive mais que a chamada.
                pRootSignature: unsafe { std::mem::transmute_copy(&self.raiz) },
                VS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: vs.as_ptr() as *const _,
                    BytecodeLength: vs.len(),
                },
                PS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: ps.as_ptr() as *const _,
                    BytecodeLength: ps.len(),
                },
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                    DepthFunc: D3D12_COMPARISON_FUNC_LESS,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formatos,
                DSVFormat: DXGI_FORMAT_D32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            };
            // SAFETY: descrição completa; bytecode vivo durante a chamada.
            let pso: ID3D12PipelineState =
                unsafe { self.device.CreateGraphicsPipelineState(&desc) }
                    .map_err(erro("CreateGraphicsPipelineState"))?;
            self.psos.push(pso);
        }
        Ok(())
    }

    fn aquecer(&mut self) -> Result<(), String> {
        self.quadro(
            0.0,
            Carga {
                amostras: 1.0,
                lotes: None,
            },
        )?;
        self.esperar_tudo()
    }

    fn quadro(&mut self, t: f32, c: Carga) -> Result<(), String> {
        let q = Quadro::novo(t, c, self.largura, self.altura);
        // SAFETY: recursos deste dispositivo; o slot de constantes e o
        // alocador do quadro só são reusados depois de a cerca do quadro
        // anterior com o mesmo índice passar.
        unsafe {
            let i = self.swap.GetCurrentBackBufferIndex() as usize;
            self.esperar(self.valores[i])?;
            let alocador = &self.alocadores[i];
            alocador.Reset().map_err(erro("Reset do alocador"))?;
            let l = &self.lista;
            l.Reset(alocador, None).map_err(erro("Reset da lista"))?;

            let slot = SLOT_CB * i as u64;
            std::ptr::copy_nonoverlapping(
                q.bytes().as_ptr(),
                self.constantes_ptr.add(slot as usize),
                q.bytes().len(),
            );

            let alvo = &self.alvos[i];
            l.ResourceBarrier(&[transicao(
                alvo,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )]);
            let rtv = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: self.heap_rtv.GetCPUDescriptorHandleForHeapStart().ptr + i * self.passo_rtv,
            };
            let dsv = self.heap_dsv.GetCPUDescriptorHandleForHeapStart();
            l.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            l.ClearRenderTargetView(rtv, &CEU, None);
            l.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, &[]);
            l.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.largura as f32,
                Height: self.altura as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            l.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: self.largura as i32,
                bottom: self.altura as i32,
            }]);
            l.SetGraphicsRootSignature(&self.raiz);
            l.SetDescriptorHeaps(&[Some(self.heap_srv.clone())]);
            l.SetGraphicsRootConstantBufferView(0, self.constantes.GetGPUVirtualAddress() + slot);
            l.SetGraphicsRootDescriptorTable(2, self.heap_srv.GetGPUDescriptorHandleForHeapStart());
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let mut atual = usize::MAX;
            for (primeira, qtd, variante) in comum::lotes(c, self.psos.len() as u32) {
                let Some(pso) = self.psos.get(variante) else {
                    break;
                };
                if variante != atual {
                    l.SetPipelineState(pso);
                    atual = variante;
                }
                let lote = [primeira, 0, 0, 0];
                l.SetGraphicsRoot32BitConstants(1, 4, lote.as_ptr() as *const _, 0);
                l.DrawInstanced(36, qtd, 0, 0);
            }
            l.ResourceBarrier(&[transicao(
                alvo,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_PRESENT,
            )]);
            l.Close().map_err(erro("Close"))?;
            self.fila
                .ExecuteCommandLists(&[Some(l.cast().map_err(erro("lista"))?)]);
            let flags = if self.tearing {
                DXGI_PRESENT_ALLOW_TEARING
            } else {
                DXGI_PRESENT(0)
            };
            self.swap.Present(0, flags).ok().map_err(erro("Present"))?;
            let v = self.proximo_valor;
            self.proximo_valor += 1;
            self.fila.Signal(&self.cerca, v).map_err(erro("Signal"))?;
            self.valores[i] = v;
        }
        Ok(())
    }
}

/// Cria a textura (4 camadas com mips), grava os comandos de cópia em
/// `lista` e a SRV em `heap_srv`. Devolve a textura e o buffer de envio, que
/// precisa viver até a GPU terminar a cópia.
unsafe fn criar_textura(
    device: &ID3D12Device,
    lista: &ID3D12GraphicsCommandList,
    heap_srv: &ID3D12DescriptorHeap,
) -> Result<(ID3D12Resource, ID3D12Resource), String> {
    let mips = comum::mips();
    let niveis = comum::texturas();
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(TEXTURA),
        Height: TEXTURA,
        DepthOrArraySize: CAMADAS as u16,
        MipLevels: mips as u16,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let n = niveis.len();
    let mut pegadas = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); n];
    let mut linhas = vec![0u32; n];
    let mut tam_linha = vec![0u64; n];
    let mut total = 0u64;
    // SAFETY: vetores com `n` posições; tudo vivo durante as chamadas.
    unsafe {
        device.GetCopyableFootprints(
            &desc,
            0,
            n as u32,
            0,
            Some(pegadas.as_mut_ptr()),
            Some(linhas.as_mut_ptr()),
            Some(tam_linha.as_mut_ptr()),
            Some(&mut total),
        );
        let mut textura: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &heap(D3D12_HEAP_TYPE_DEFAULT),
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut textura,
            )
            .map_err(erro("textura"))?;
        let textura = textura.ok_or("sem textura")?;
        let mut envio: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &heap(D3D12_HEAP_TYPE_UPLOAD),
                D3D12_HEAP_FLAG_NONE,
                &desc_buffer(total),
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut envio,
            )
            .map_err(erro("buffer de envio"))?;
        let envio = envio.ok_or("sem buffer de envio")?;
        let mut ptr = std::ptr::null_mut();
        envio.Map(0, None, Some(&mut ptr)).map_err(erro("Map"))?;
        let base = ptr as *mut u8;
        // Subrecurso = mip + camada × mips, a mesma ordem de `texturas()`.
        for (s, nivel) in niveis.iter().enumerate() {
            let p = &pegadas[s];
            let origem_linha = (TEXTURA >> (s as u32 % mips)).max(1) as usize * 4;
            for y in 0..linhas[s] as usize {
                std::ptr::copy_nonoverlapping(
                    nivel.as_ptr().add(y * origem_linha),
                    base.add(p.Offset as usize + y * p.Footprint.RowPitch as usize),
                    origem_linha,
                );
            }
        }
        envio.Unmap(0, None);
        for (s, p) in pegadas.iter().enumerate() {
            let destino = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&textura),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: s as u32,
                },
            };
            let origem = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&envio),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: *p,
                },
            };
            lista.CopyTextureRegion(&destino, 0, 0, 0, &origem, None);
        }
        lista.ResourceBarrier(&[transicao(
            &textura,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )]);
        device.CreateShaderResourceView(
            &textura,
            Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                        MostDetailedMip: 0,
                        MipLevels: mips,
                        FirstArraySlice: 0,
                        ArraySize: CAMADAS,
                        PlaneSlice: 0,
                        ResourceMinLODClamp: 0.0,
                    },
                },
            }),
            heap_srv.GetCPUDescriptorHandleForHeapStart(),
        );
        Ok((textura, envio))
    }
}

//! Backend Vulkan: a mesma cena em WGSL (`cena.wgsl`), convertida para SPIR-V
//! pelo naga, com dois quadros em voo e apresentação `IMMEDIATE` (tearing).
//!
//! Usa o `vulkan-1.dll` que vem com o driver; não precisa do Vulkan SDK. Os
//! objetos ficam vivos até o processo terminar: o simulador roda uma sessão
//! e sai, e no fim só a swap chain e a superfície são destruídas.

use std::path::Path;

use ash::vk;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::comum::{self, CAMADAS, CEU, Carga, Quadro, TEXTURA};

const FONTE: &str = include_str!("cena.wgsl");
/// Quadros em voo.
const QUADROS: usize = 2;
const FORMATO_PROF: vk::Format = vk::Format::D32_SFLOAT;
const FORMATO_TEX: vk::Format = vk::Format::R8G8B8A8_UNORM;

fn erro(contexto: &str) -> impl Fn(vk::Result) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

pub struct Vulkan {
    _entry: ash::Entry,
    _instancia: ash::Instance,
    ext_superficie: ash::khr::surface::Instance,
    superficie: vk::SurfaceKHR,
    device: ash::Device,
    ext_swap: ash::khr::swapchain::Device,
    swap: vk::SwapchainKHR,
    fila: vk::Queue,
    passo: vk::RenderPass,
    framebuffers: Vec<vk::Framebuffer>,
    cmds: Vec<vk::CommandBuffer>,
    adquirida: Vec<vk::Semaphore>,
    /// Um por imagem da swap chain.
    pronta: Vec<vk::Semaphore>,
    cercas: Vec<vk::Fence>,
    layout: vk::PipelineLayout,
    conjunto: vk::DescriptorSet,
    pipelines: Vec<vk::Pipeline>,
    atual: usize,
    largura: u32,
    altura: u32,
    tearing: bool,
}

/// SPIR-V de um estágio da cena, do cache em disco ou gerado agora.
fn spirv(pasta: &str, entrada: &str, variante: u32) -> Result<Vec<u32>, String> {
    let fonte = FONTE.replace(
        "const VARIANTE: f32 = 0.0;",
        &format!("const VARIANTE: f32 = {variante}.0;"),
    );
    let chave = comum::fnv1a(format!("{fonte}|{entrada}|naga30").as_bytes());
    let caminho = Path::new(pasta).join(format!("{chave:016x}.spv"));
    if let Ok(b) = std::fs::read(&caminho) {
        if b.len() % 4 == 0 && !b.is_empty() {
            return Ok(b
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect());
        }
    }
    let modulo = naga::front::wgsl::parse_str(&fonte)
        .map_err(|e| format!("WGSL: {}", e.emit_to_string(&fonte)))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::IMMEDIATES,
    )
    .validate(&modulo)
    .map_err(|e| format!("validação WGSL: {}", e.emit_to_string(&fonte)))?;
    let estagio = if entrada == "vs" {
        naga::ShaderStage::Vertex
    } else {
        naga::ShaderStage::Fragment
    };
    let opcoes = naga::back::spv::Options {
        // Y para baixo no recorte do Vulkan; sem informação de depuração.
        flags: naga::back::spv::WriterFlags::ADJUST_COORDINATE_SPACE
            | naga::back::spv::WriterFlags::LABEL_VARYINGS,
        ..Default::default()
    };
    let palavras = naga::back::spv::write_vec(
        &modulo,
        &info,
        &opcoes,
        Some(&naga::back::spv::PipelineOptions {
            shader_stage: estagio,
            entry_point: entrada.into(),
        }),
    )
    .map_err(|e| format!("SPIR-V: {e}"))?;
    let bytes: Vec<u8> = palavras.iter().flat_map(|p| p.to_le_bytes()).collect();
    let _ = std::fs::create_dir_all(pasta);
    let _ = std::fs::write(&caminho, bytes);
    Ok(palavras)
}

/// Tipo de memória com os bits de `req` e as propriedades pedidas.
fn tipo_memoria(
    instancia: &ash::Instance,
    fisico: vk::PhysicalDevice,
    bits: u32,
    props: vk::MemoryPropertyFlags,
) -> Result<u32, String> {
    // SAFETY: dispositivo físico vindo desta instância.
    let m = unsafe { instancia.get_physical_device_memory_properties(fisico) };
    (0..m.memory_type_count)
        .find(|&i| {
            bits & (1 << i) != 0 && m.memory_types[i as usize].property_flags.contains(props)
        })
        .ok_or_else(|| format!("sem memória {props:?}"))
}

impl Vulkan {
    pub fn novo(hwnd: HWND, largura: u32, altura: u32) -> Result<Self, String> {
        // SAFETY: chamadas Vulkan com estruturas preenchidas aqui; os handles
        // passados vêm deste mesmo dispositivo/instância.
        unsafe {
            let entry = ash::Entry::load().map_err(|e| format!("vulkan-1.dll: {e}"))?;
            let app = vk::ApplicationInfo::default()
                .application_name(c"nvt-sim")
                .api_version(vk::API_VERSION_1_1);
            let extensoes = [
                ash::khr::surface::NAME.as_ptr(),
                ash::khr::win32_surface::NAME.as_ptr(),
            ];
            let instancia = entry
                .create_instance(
                    &vk::InstanceCreateInfo::default()
                        .application_info(&app)
                        .enabled_extension_names(&extensoes),
                    None,
                )
                .map_err(erro("vkCreateInstance"))?;
            let ext_superficie = ash::khr::surface::Instance::new(&entry, &instancia);
            let modulo = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
            let superficie = ash::khr::win32_surface::Instance::new(&entry, &instancia)
                .create_win32_surface(
                    &vk::Win32SurfaceCreateInfoKHR::default()
                        .hinstance(modulo.0 as vk::HINSTANCE)
                        .hwnd(hwnd.0 as vk::HWND),
                    None,
                )
                .map_err(erro("vkCreateWin32SurfaceKHR"))?;

            // GPU: a NVIDIA, se houver, com uma fila gráfica que apresenta.
            let mut escolha = None;
            for f in instancia
                .enumerate_physical_devices()
                .map_err(erro("vkEnumeratePhysicalDevices"))?
            {
                let props = instancia.get_physical_device_properties(f);
                let familia = instancia
                    .get_physical_device_queue_family_properties(f)
                    .iter()
                    .enumerate()
                    .position(|(i, q)| {
                        q.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                            && ext_superficie
                                .get_physical_device_surface_support(f, i as u32, superficie)
                                .unwrap_or(false)
                    });
                let Some(familia) = familia else { continue };
                let nvidia = props.vendor_id == 0x10DE;
                if escolha.is_none() || nvidia {
                    escolha = Some((f, familia as u32));
                }
                if nvidia {
                    break;
                }
            }
            let (fisico, familia) = escolha.ok_or("nenhuma GPU Vulkan apresenta nesta janela")?;

            let prioridade = [1.0];
            let filas = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(familia)
                .queue_priorities(&prioridade)];
            let recursos = vk::PhysicalDeviceFeatures::default().sampler_anisotropy(true);
            let ext_dev = [ash::khr::swapchain::NAME.as_ptr()];
            let device = instancia
                .create_device(
                    fisico,
                    &vk::DeviceCreateInfo::default()
                        .queue_create_infos(&filas)
                        .enabled_features(&recursos)
                        .enabled_extension_names(&ext_dev),
                    None,
                )
                .map_err(erro("vkCreateDevice"))?;
            let fila = device.get_device_queue(familia, 0);

            // Swap chain: IMMEDIATE (sem V-Sync, com tearing) se houver.
            let ext_swap = ash::khr::swapchain::Device::new(&instancia, &device);
            let caps = ext_superficie
                .get_physical_device_surface_capabilities(fisico, superficie)
                .map_err(erro("capacidades da superfície"))?;
            let modos = ext_superficie
                .get_physical_device_surface_present_modes(fisico, superficie)
                .map_err(erro("modos de apresentação"))?;
            let tearing = modos.contains(&vk::PresentModeKHR::IMMEDIATE);
            let modo = if tearing {
                vk::PresentModeKHR::IMMEDIATE
            } else {
                vk::PresentModeKHR::FIFO
            };
            let formatos = ext_superficie
                .get_physical_device_surface_formats(fisico, superficie)
                .map_err(erro("formatos da superfície"))?;
            let formato = formatos
                .iter()
                .find(|f| {
                    matches!(
                        f.format,
                        vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM
                    )
                })
                .or(formatos.first())
                .copied()
                .ok_or("superfície sem formatos")?;
            let extensao = if caps.current_extent.width == u32::MAX {
                vk::Extent2D {
                    width: largura,
                    height: altura,
                }
            } else {
                caps.current_extent
            };
            let mut imagens_min = caps.min_image_count.max(QUADROS as u32);
            if caps.max_image_count > 0 {
                imagens_min = imagens_min.min(caps.max_image_count);
            }
            let swap = ext_swap
                .create_swapchain(
                    &vk::SwapchainCreateInfoKHR::default()
                        .surface(superficie)
                        .min_image_count(imagens_min)
                        .image_format(formato.format)
                        .image_color_space(formato.color_space)
                        .image_extent(extensao)
                        .image_array_layers(1)
                        .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                        .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                        .pre_transform(caps.current_transform)
                        .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                        .present_mode(modo)
                        .clipped(true),
                    None,
                )
                .map_err(erro("vkCreateSwapchainKHR"))?;
            let imagens = ext_swap
                .get_swapchain_images(swap)
                .map_err(erro("imagens da swap chain"))?;
            let (largura, altura) = (extensao.width, extensao.height);

            let vista = |imagem: vk::Image,
                         formato: vk::Format,
                         aspecto: vk::ImageAspectFlags,
                         tipo: vk::ImageViewType,
                         mips: u32,
                         camadas: u32| {
                device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(imagem)
                        .view_type(tipo)
                        .format(formato)
                        .subresource_range(
                            vk::ImageSubresourceRange::default()
                                .aspect_mask(aspecto)
                                .level_count(mips)
                                .layer_count(camadas),
                        ),
                    None,
                )
            };

            // Profundidade.
            let (prof, _) = imagem(
                &instancia,
                fisico,
                &device,
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(FORMATO_PROF)
                    .extent(vk::Extent3D {
                        width: largura,
                        height: altura,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT),
            )?;
            let vista_prof = vista(
                prof,
                FORMATO_PROF,
                vk::ImageAspectFlags::DEPTH,
                vk::ImageViewType::TYPE_2D,
                1,
                1,
            )
            .map_err(erro("vista de profundidade"))?;

            // Passo de renderização: cor (apresentada) + profundidade.
            let anexos = [
                vk::AttachmentDescription::default()
                    .format(formato.format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::PRESENT_SRC_KHR),
                vk::AttachmentDescription::default()
                    .format(FORMATO_PROF)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            ];
            let ref_cor = [vk::AttachmentReference {
                attachment: 0,
                layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            }];
            let ref_prof = vk::AttachmentReference {
                attachment: 1,
                layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            };
            let subpassos = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&ref_cor)
                .depth_stencil_attachment(&ref_prof)];
            let estagios = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS;
            let dependencias = [vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(estagios)
                .dst_stage_mask(estagios)
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                )];
            let passo = device
                .create_render_pass(
                    &vk::RenderPassCreateInfo::default()
                        .attachments(&anexos)
                        .subpasses(&subpassos)
                        .dependencies(&dependencias),
                    None,
                )
                .map_err(erro("vkCreateRenderPass"))?;
            let mut framebuffers = Vec::new();
            for &im in &imagens {
                let v = vista(
                    im,
                    formato.format,
                    vk::ImageAspectFlags::COLOR,
                    vk::ImageViewType::TYPE_2D,
                    1,
                    1,
                )
                .map_err(erro("vista da swap chain"))?;
                let anexos = [v, vista_prof];
                framebuffers.push(
                    device
                        .create_framebuffer(
                            &vk::FramebufferCreateInfo::default()
                                .render_pass(passo)
                                .attachments(&anexos)
                                .width(largura)
                                .height(altura)
                                .layers(1),
                            None,
                        )
                        .map_err(erro("vkCreateFramebuffer"))?,
                );
            }

            // Comandos e sincronização.
            let pool = device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(familia)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .map_err(erro("vkCreateCommandPool"))?;
            let cmds = device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(QUADROS as u32 + 1),
                )
                .map_err(erro("vkAllocateCommandBuffers"))?;
            let semaforo = || {
                device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                    .map_err(erro("vkCreateSemaphore"))
            };
            let adquirida = (0..QUADROS).map(|_| semaforo()).collect::<Result<_, _>>()?;
            let pronta = (0..imagens.len())
                .map(|_| semaforo())
                .collect::<Result<_, _>>()?;
            let cercas = (0..QUADROS)
                .map(|_| {
                    device
                        .create_fence(
                            &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                            None,
                        )
                        .map_err(erro("vkCreateFence"))
                })
                .collect::<Result<_, _>>()?;

            // Textura e sampler.
            let textura = criar_textura(&instancia, fisico, &device, fila, cmds[QUADROS])?;
            let vista_tex = vista(
                textura,
                FORMATO_TEX,
                vk::ImageAspectFlags::COLOR,
                vk::ImageViewType::TYPE_2D_ARRAY,
                comum::mips(),
                CAMADAS,
            )
            .map_err(erro("vista da textura"))?;
            let sampler = device
                .create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::LINEAR)
                        .min_filter(vk::Filter::LINEAR)
                        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                        .address_mode_u(vk::SamplerAddressMode::REPEAT)
                        .address_mode_v(vk::SamplerAddressMode::REPEAT)
                        .address_mode_w(vk::SamplerAddressMode::REPEAT)
                        .anisotropy_enable(true)
                        .max_anisotropy(16.0)
                        .max_lod(vk::LOD_CLAMP_NONE),
                    None,
                )
                .map_err(erro("vkCreateSampler"))?;

            // Descritores e layout do pipeline.
            let ligacoes = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            ];
            let layout_conjunto = device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ligacoes),
                    None,
                )
                .map_err(erro("vkCreateDescriptorSetLayout"))?;
            let tamanhos = [
                vk::DescriptorPoolSize {
                    ty: vk::DescriptorType::SAMPLED_IMAGE,
                    descriptor_count: 1,
                },
                vk::DescriptorPoolSize {
                    ty: vk::DescriptorType::SAMPLER,
                    descriptor_count: 1,
                },
            ];
            let pool_desc = device
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&tamanhos),
                    None,
                )
                .map_err(erro("vkCreateDescriptorPool"))?;
            let layouts = [layout_conjunto];
            let conjunto = device
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(pool_desc)
                        .set_layouts(&layouts),
                )
                .map_err(erro("vkAllocateDescriptorSets"))?[0];
            let info_img = [vk::DescriptorImageInfo::default()
                .image_view(vista_tex)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let info_sampler = [vk::DescriptorImageInfo::default().sampler(sampler)];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(conjunto)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&info_img),
                    vk::WriteDescriptorSet::default()
                        .dst_set(conjunto)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&info_sampler),
                ],
                &[],
            );
            let faixas = [vk::PushConstantRange {
                stage_flags: vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                offset: 0,
                size: std::mem::size_of::<Quadro>() as u32,
            }];
            let layout = device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&layouts)
                        .push_constant_ranges(&faixas),
                    None,
                )
                .map_err(erro("vkCreatePipelineLayout"))?;

            Ok(Self {
                _entry: entry,
                _instancia: instancia,
                ext_superficie,
                superficie,
                device,
                ext_swap,
                swap,
                fila,
                passo,
                framebuffers,
                cmds,
                adquirida,
                pronta,
                cercas,
                layout,
                conjunto,
                pipelines: Vec::new(),
                atual: 0,
                largura,
                altura,
                tearing,
            })
        }
    }

    fn modulo(&self, palavras: &[u32]) -> Result<vk::ShaderModule, String> {
        // SAFETY: SPIR-V validado pelo naga.
        unsafe {
            self.device
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(palavras), None)
        }
        .map_err(erro("vkCreateShaderModule"))
    }
}

/// Imagem com memória própria em DEVICE_LOCAL.
unsafe fn imagem(
    instancia: &ash::Instance,
    fisico: vk::PhysicalDevice,
    device: &ash::Device,
    info: &vk::ImageCreateInfo<'_>,
) -> Result<(vk::Image, vk::DeviceMemory), String> {
    // SAFETY: descrição completa; memória ligada logo após a criação.
    unsafe {
        let im = device
            .create_image(info, None)
            .map_err(erro("vkCreateImage"))?;
        let req = device.get_image_memory_requirements(im);
        let mem = device
            .allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(tipo_memoria(
                        instancia,
                        fisico,
                        req.memory_type_bits,
                        vk::MemoryPropertyFlags::DEVICE_LOCAL,
                    )?),
                None,
            )
            .map_err(erro("vkAllocateMemory"))?;
        device
            .bind_image_memory(im, mem, 0)
            .map_err(erro("vkBindImageMemory"))?;
        Ok((im, mem))
    }
}

/// Textura (4 camadas com mips), enviada por um buffer temporário. Espera a
/// fila terminar antes de voltar.
unsafe fn criar_textura(
    instancia: &ash::Instance,
    fisico: vk::PhysicalDevice,
    device: &ash::Device,
    fila: vk::Queue,
    cmd: vk::CommandBuffer,
) -> Result<vk::Image, String> {
    let mips = comum::mips();
    let niveis = comum::texturas();
    let total: usize = niveis.iter().map(Vec::len).sum();
    // SAFETY: recursos criados aqui; o buffer temporário só é liberado depois
    // de a fila terminar a cópia.
    unsafe {
        let (tex, _) = imagem(
            instancia,
            fisico,
            device,
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(FORMATO_TEX)
                .extent(vk::Extent3D {
                    width: TEXTURA,
                    height: TEXTURA,
                    depth: 1,
                })
                .mip_levels(mips)
                .array_layers(CAMADAS)
                .samples(vk::SampleCountFlags::TYPE_1)
                .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED),
        )?;
        let buffer = device
            .create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(total as u64)
                    .usage(vk::BufferUsageFlags::TRANSFER_SRC),
                None,
            )
            .map_err(erro("vkCreateBuffer"))?;
        let req = device.get_buffer_memory_requirements(buffer);
        let mem = device
            .allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(tipo_memoria(
                        instancia,
                        fisico,
                        req.memory_type_bits,
                        vk::MemoryPropertyFlags::HOST_VISIBLE
                            | vk::MemoryPropertyFlags::HOST_COHERENT,
                    )?),
                None,
            )
            .map_err(erro("vkAllocateMemory"))?;
        device
            .bind_buffer_memory(buffer, mem, 0)
            .map_err(erro("vkBindBufferMemory"))?;
        let ptr = device
            .map_memory(mem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            .map_err(erro("vkMapMemory"))? as *mut u8;
        let mut regioes = Vec::with_capacity(niveis.len());
        let mut deslocamento = 0usize;
        for (s, nivel) in niveis.iter().enumerate() {
            std::ptr::copy_nonoverlapping(nivel.as_ptr(), ptr.add(deslocamento), nivel.len());
            let (camada, mip) = (s as u32 / mips, s as u32 % mips);
            let lado = (TEXTURA >> mip).max(1);
            regioes.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(deslocamento as u64)
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: mip,
                        base_array_layer: camada,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width: lado,
                        height: lado,
                        depth: 1,
                    }),
            );
            deslocamento += nivel.len();
        }
        device.unmap_memory(mem);

        let faixa = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(mips)
            .layer_count(CAMADAS);
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(erro("vkBeginCommandBuffer"))?;
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[vk::ImageMemoryBarrier::default()
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(tex)
                .subresource_range(faixa)],
        );
        device.cmd_copy_buffer_to_image(
            cmd,
            buffer,
            tex,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &regioes,
        );
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(tex)
                .subresource_range(faixa)],
        );
        device
            .end_command_buffer(cmd)
            .map_err(erro("vkEndCommandBuffer"))?;
        let cmds = [cmd];
        device
            .queue_submit(
                fila,
                &[vk::SubmitInfo::default().command_buffers(&cmds)],
                vk::Fence::null(),
            )
            .map_err(erro("vkQueueSubmit"))?;
        device
            .queue_wait_idle(fila)
            .map_err(erro("vkQueueWaitIdle"))?;
        device.destroy_buffer(buffer, None);
        device.free_memory(mem, None);
        Ok(tex)
    }
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // SAFETY: espera a GPU antes de destruir; nada mais usa estes objetos.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.ext_swap.destroy_swapchain(self.swap, None);
            self.ext_superficie.destroy_surface(self.superficie, None);
        }
    }
}

impl comum::Render for Vulkan {
    fn tearing(&self) -> bool {
        self.tearing
    }

    fn criar_shaders(&mut self, variantes: u32, pasta: &str) -> Result<(), String> {
        let vs = self.modulo(&spirv(pasta, "vs", 0)?)?;
        self.pipelines.clear();
        let viewports = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: self.largura as f32,
            height: self.altura as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let tesouras = [vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: vk::Extent2D {
                width: self.largura,
                height: self.altura,
            },
        }];
        let entrada = vk::PipelineVertexInputStateCreateInfo::default();
        let montagem = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let vp = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&tesouras);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let amostragem = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let prof = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS);
        let mistura_anexos = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let mistura =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&mistura_anexos);
        for i in 0..variantes {
            let fs = self.modulo(&spirv(pasta, "ps", i)?)?;
            let estagios = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(vs)
                    .name(c"vs"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(fs)
                    .name(c"ps"),
            ];
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&estagios)
                .vertex_input_state(&entrada)
                .input_assembly_state(&montagem)
                .viewport_state(&vp)
                .rasterization_state(&raster)
                .multisample_state(&amostragem)
                .depth_stencil_state(&prof)
                .color_blend_state(&mistura)
                .layout(self.layout)
                .render_pass(self.passo)
                .subpass(0);
            // SAFETY: estados vivos durante a chamada.
            let p = unsafe {
                self.device
                    .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
            }
            .map_err(|(_, e)| format!("vkCreateGraphicsPipelines: {e}"))?;
            self.pipelines.extend(p);
            // SAFETY: o módulo não é mais necessário depois do pipeline.
            unsafe { self.device.destroy_shader_module(fs, None) };
        }
        // SAFETY: idem.
        unsafe { self.device.destroy_shader_module(vs, None) };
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
        // SAFETY: dispositivo vivo.
        unsafe { self.device.device_wait_idle() }.map_err(erro("vkDeviceWaitIdle"))
    }

    fn quadro(&mut self, t: f32, c: Carga) -> Result<(), String> {
        let q = Quadro::novo(t, c, self.largura, self.altura);
        let f = self.atual;
        let d = &self.device;
        // SAFETY: o buffer de comandos e os semáforos do quadro `f` só são
        // reusados depois de a cerca dele passar.
        unsafe {
            d.wait_for_fences(&[self.cercas[f]], true, u64::MAX)
                .map_err(erro("vkWaitForFences"))?;
            let (img, _) = self
                .ext_swap
                .acquire_next_image(self.swap, u64::MAX, self.adquirida[f], vk::Fence::null())
                .map_err(erro("vkAcquireNextImageKHR"))?;
            d.reset_fences(&[self.cercas[f]])
                .map_err(erro("vkResetFences"))?;
            let cmd = self.cmds[f];
            d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
                .map_err(erro("vkResetCommandBuffer"))?;
            d.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(erro("vkBeginCommandBuffer"))?;
            let limpar = [
                vk::ClearValue {
                    color: vk::ClearColorValue { float32: CEU },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];
            d.cmd_begin_render_pass(
                cmd,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.passo)
                    .framebuffer(self.framebuffers[img as usize])
                    .render_area(vk::Rect2D {
                        offset: vk::Offset2D::default(),
                        extent: vk::Extent2D {
                            width: self.largura,
                            height: self.altura,
                        },
                    })
                    .clear_values(&limpar),
                vk::SubpassContents::INLINE,
            );
            d.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                0,
                &[self.conjunto],
                &[],
            );
            d.cmd_push_constants(
                cmd,
                self.layout,
                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                0,
                q.bytes(),
            );
            let mut ligado = usize::MAX;
            for (primeira, qtd, variante) in comum::lotes(c, self.pipelines.len() as u32) {
                let Some(&p) = self.pipelines.get(variante) else {
                    break;
                };
                if variante != ligado {
                    d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, p);
                    ligado = variante;
                }
                d.cmd_draw(cmd, 36, qtd, 0, primeira);
            }
            d.cmd_end_render_pass(cmd);
            d.end_command_buffer(cmd)
                .map_err(erro("vkEndCommandBuffer"))?;
            let espera = [self.adquirida[f]];
            let estagios = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let sinal = [self.pronta[img as usize]];
            let cmds = [cmd];
            d.queue_submit(
                self.fila,
                &[vk::SubmitInfo::default()
                    .wait_semaphores(&espera)
                    .wait_dst_stage_mask(&estagios)
                    .command_buffers(&cmds)
                    .signal_semaphores(&sinal)],
                self.cercas[f],
            )
            .map_err(erro("vkQueueSubmit"))?;
            let swaps = [self.swap];
            let imagens = [img];
            self.ext_swap
                .queue_present(
                    self.fila,
                    &vk::PresentInfoKHR::default()
                        .wait_semaphores(&sinal)
                        .swapchains(&swaps)
                        .image_indices(&imagens),
                )
                .map_err(erro("vkQueuePresentKHR"))?;
        }
        self.atual = (f + 1) % QUADROS;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn wgsl_vira_spirv() {
        let pasta = std::env::temp_dir().join(format!("nvt-sim-spv-{}", std::process::id()));
        let pasta = pasta.to_string_lossy().into_owned();
        let vs = spirv(&pasta, "vs", 0).unwrap();
        let ps1 = spirv(&pasta, "ps", 1).unwrap();
        let ps2 = spirv(&pasta, "ps", 2).unwrap();
        // Número mágico do SPIR-V e variantes diferentes de fato.
        assert_eq!(vs[0], 0x0723_0203);
        assert_ne!(ps1, ps2);
        // Do cache, igual.
        assert_eq!(spirv(&pasta, "ps", 1).unwrap(), ps1);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}

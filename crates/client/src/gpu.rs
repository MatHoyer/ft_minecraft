use std::{borrow::Cow, error::Error, sync::Arc};

use winit::{dpi::PhysicalSize, window::Window};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The first pass only writes what each pixel is: its color, then its normal and
/// how much of the sky's light it gets. Lighting comes later, once per pixel.
pub const SURFACE_FORMATS: [wgpu::TextureFormat; 2] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgba8Unorm,
];
pub const SURFACE_TARGETS: [Option<wgpu::ColorTargetState>; 2] = [
    Some(plain_target(SURFACE_FORMATS[0])),
    Some(plain_target(SURFACE_FORMATS[1])),
];

pub const fn plain_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

pub fn device_needs() -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        required_limits: crate::textures::limits(),
        ..Default::default()
    }
}

/// The graphics card, and the window surface we draw on.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    surface: wgpu::Surface<'static>,
}

impl Gpu {
    pub fn new(window: Arc<Window>) -> Result<Self, Box<dyn Error>> {
        let size = window.inner_size();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        log::info!("graphics card: {} ({:?})", info.name, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&device_needs()))?;
        // By default wgpu panics here, and any crash fails the evaluation.
        device.on_uncaptured_error(Arc::new(|error| log::error!("GPU error: {error}")));

        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw to the window")?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = format;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);

        Ok(Self {
            device,
            queue,
            config,
            surface,
        })
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        // A minimised window has size 0, which is not a valid surface.
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Draws one frame. Returns false if the window can't be drawn to right now.
    pub fn draw(
        &self,
        window: &Window,
        content: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> bool {
        use wgpu::CurrentSurfaceTexture::*;
        let frame = match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => frame,
            Outdated | Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            Timeout | Occluded | Validation => return false,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        content(&mut encoder, &view);
        self.queue.submit([encoder.finish()]);
        window.pre_present_notify();
        self.queue.present(frame);
        true
    }
}

/// An image that is drawn by one pass and read by the next ones.
pub fn create_target(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    layers: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Keeps the closest thing. Depth is reversed: 1 is close, 0 is infinitely far.
pub fn depth_state(writes: bool) -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(writes),
        depth_compare: Some(wgpu::CompareFunction::Greater),
        stencil: Default::default(),
        bias: Default::default(),
    })
}

/// What differs from one pipeline to the next. The shader's entry points must
/// be called `vertex` and `fragment` unless told otherwise.
pub struct PipelineOptions<'a> {
    pub label: &'a str,
    pub source: Cow<'a, str>,
    pub vertex: &'a str,
    pub fragment: &'a str,
    pub layouts: &'a [&'a wgpu::BindGroupLayout],
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub targets: &'a [Option<wgpu::ColorTargetState>],
    pub depth: Option<wgpu::DepthStencilState>,
    pub cull_mode: Option<wgpu::Face>,
}

impl Default for PipelineOptions<'_> {
    fn default() -> Self {
        Self {
            label: "",
            source: "".into(),
            vertex: "vertex",
            fragment: "fragment",
            layouts: &[],
            buffers: &[],
            targets: &[],
            depth: None,
            cull_mode: None,
        }
    }
}

pub fn create_pipeline(device: &wgpu::Device, options: PipelineOptions) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(options.label),
        source: wgpu::ShaderSource::Wgsl(options.source),
    });
    let layouts: Vec<_> = options.layouts.iter().copied().map(Some).collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(options.label),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(options.label),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            }),
        ),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(options.vertex),
            compilation_options: Default::default(),
            buffers: options.buffers,
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: options.cull_mode,
            ..Default::default()
        },
        depth_stencil: options.depth,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(options.fragment),
            compilation_options: Default::default(),
            targets: options.targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Something that shaders can read.
pub enum Resource<'a> {
    Uniform(&'a wgpu::Buffer),
    Texture(&'a wgpu::TextureView),
    TextureArray(&'a wgpu::TextureView),
    Depth(&'a wgpu::TextureView),
    DepthArray(&'a wgpu::TextureView),
    Sampler(&'a wgpu::Sampler),
    ShadowSampler(&'a wgpu::Sampler),
}

/// Makes resources available to shaders, as bindings 0, 1, 2...
pub fn bind(
    device: &wgpu::Device,
    label: &str,
    resources: &[Resource],
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    use wgpu::{BindingType, TextureSampleType, TextureViewDimension};
    let texture = |sample_type, view_dimension| BindingType::Texture {
        sample_type,
        view_dimension,
        multisampled: false,
    };
    let color = TextureSampleType::Float { filterable: true };
    let (types, entries): (Vec<_>, Vec<_>) = resources
        .iter()
        .zip(0..)
        .map(|(resource, binding)| {
            let ty = match resource {
                Resource::Uniform(_) => BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                Resource::Texture(_) => texture(color, TextureViewDimension::D2),
                Resource::TextureArray(_) => texture(color, TextureViewDimension::D2Array),
                Resource::Depth(_) => texture(TextureSampleType::Depth, TextureViewDimension::D2),
                Resource::DepthArray(_) => {
                    texture(TextureSampleType::Depth, TextureViewDimension::D2Array)
                }
                Resource::Sampler(_) => BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                Resource::ShadowSampler(_) => {
                    BindingType::Sampler(wgpu::SamplerBindingType::Comparison)
                }
            };
            let layout = wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            };
            let resource = match resource {
                Resource::Uniform(buffer) => buffer.as_entire_binding(),
                Resource::Texture(view)
                | Resource::TextureArray(view)
                | Resource::Depth(view)
                | Resource::DepthArray(view) => wgpu::BindingResource::TextureView(view),
                Resource::Sampler(sampler) | Resource::ShadowSampler(sampler) => {
                    wgpu::BindingResource::Sampler(sampler)
                }
            };
            (layout, wgpu::BindGroupEntry { binding, resource })
        })
        .unzip();
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &types,
    });
    let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &layout,
        entries: &entries,
    });
    (layout, bindings)
}

pub fn create_vertex_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("changes every frame"),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Replaces what is in a buffer, and the buffer itself if it is too small.
pub fn refill(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &mut wgpu::Buffer, bytes: &[u8]) {
    if bytes.len() as u64 > buffer.size() {
        *buffer = create_vertex_buffer(device, bytes.len().next_power_of_two() as u64);
    }
    queue.write_buffer(buffer, 0, bytes);
}

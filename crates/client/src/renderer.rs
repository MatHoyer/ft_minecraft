use std::time::Instant;

use glam::{DVec3, IVec3, Mat4, Vec2, Vec3};
use world::{CHUNK_SIZE, Realm};

use crate::{
    camera::Camera,
    chunks::Chunks,
    gpu::{self, DEPTH_FORMAT, PipelineOptions, Resource, SURFACE_FORMATS, plain_target},
    models::{BoxPainter, Boxes},
    sky::Sky,
    textures::BlockTextures,
    ui::{Ui, UiPainter},
};

/// The same values as in the shaders.
const SHADOW_SIZES: [f64; 2] = [36.0, 200.0];
const CLOUD_CELL: f64 = 12.0;
const CLOUD_PERIOD: f64 = 256.0;

/// Pixels on each side of a shadow map.
const SHADOW_PIXELS: u32 = 2048;
/// How far in front of and behind the camera things throw shadows, in blocks.
const SHADOW_DEPTH: f32 = 320.0;
/// Blocks per second.
const CLOUD_SPEED: f64 = 1.5;
/// Waves repeat after this, before f32 loses precision.
const TIME_PERIOD: f64 = std::f64::consts::TAU * 100.0;

/// Same layout as `View` in the shaders.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct View {
    to_screen: Mat4,
    from_screen: Mat4,
    to_shadow: [Mat4; 2],
    camera: Vec3,
    time: f32,
    camera_chunk: IVec3,
    under_water: u32,
    cloud_grid: Vec2,
    altitude: f32,
    daylight: f32,
    light_direction: Vec3,
    glow: f32,
    light_color: Vec3,
    /// 0 for the overworld, 1 for the Nether, 2 for the End.
    realm: u32,
    sun: Vec3,
    /// Nothing is dark with 1.
    night_vision: f32,
    /// How bad the weather is, and the light of lightning, up to 1.
    gloom: f32,
    flash: f32,
    padding: [f32; 2],
}

/// What to draw this frame, besides the chunks.
pub struct Scene<'a> {
    pub camera: &'a Camera,
    pub under_water: bool,
    pub night_vision: bool,
    /// How bad the weather is, and the light of lightning, up to 1.
    pub gloom: f32,
    pub flash: f32,
    /// Seconds since the sun rose.
    pub time: f64,
    pub boxes: &'a Boxes,
    pub ui: &'a Ui,
    /// Of compasses, then of clocks: where they point, from the top, clockwise.
    pub dials: [f32; 2],
}

/// A view, and how shaders reach it.
struct ViewBuffer {
    buffer: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bindings: wgpu::BindGroup,
}

impl ViewBuffer {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (layout, bindings) = gpu::bind(device, "view", &[Resource::Uniform(&buffer)]);
        Self {
            buffer,
            layout,
            bindings,
        }
    }

    fn write(&self, queue: &wgpu::Queue, view: &View) {
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(view));
    }
}

/// The images between the passes. They have the size of the window.
struct Targets {
    colors: wgpu::TextureView,
    normals: wgpu::TextureView,
    depth: wgpu::TextureView,
    occlusion: wgpu::TextureView,
    smooth_occlusion: wgpu::TextureView,
    /// What each pass reads.
    for_occlusion: (wgpu::BindGroupLayout, wgpu::BindGroup),
    for_blur: (wgpu::BindGroupLayout, wgpu::BindGroup),
    for_lighting: (wgpu::BindGroupLayout, wgpu::BindGroup),
}

const OCCLUSION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

impl Targets {
    fn new(device: &wgpu::Device, size: (u32, u32), shadows: &Shadows) -> Self {
        let create = |label, format| {
            gpu::create_target(device, label, size, 1, format).create_view(&Default::default())
        };
        let colors = create("colors", SURFACE_FORMATS[0]);
        let normals = create("normals", SURFACE_FORMATS[1]);
        let depth = create("depth", DEPTH_FORMAT);
        let occlusion = create("occlusion", OCCLUSION_FORMAT);
        let smooth_occlusion = create("smooth occlusion", OCCLUSION_FORMAT);
        Self {
            for_occlusion: gpu::bind(
                device,
                "occlusion",
                &[Resource::Depth(&depth), Resource::Texture(&normals)],
            ),
            for_blur: gpu::bind(
                device,
                "blur",
                &[Resource::Texture(&occlusion), Resource::Depth(&depth)],
            ),
            for_lighting: gpu::bind(
                device,
                "lighting",
                &[
                    Resource::Texture(&colors),
                    Resource::Texture(&normals),
                    Resource::Depth(&depth),
                    Resource::Texture(&smooth_occlusion),
                    Resource::DepthArray(&shadows.maps),
                    Resource::ShadowSampler(&shadows.sampler),
                ],
            ),
            colors,
            normals,
            depth,
            occlusion,
            smooth_occlusion,
        }
    }
}

/// The world seen from the sun: what it doesn't see is in the shadow. A first
/// map covers what is near with many details, a second one the rest.
struct Shadows {
    maps: wgpu::TextureView,
    layers: [wgpu::TextureView; 2],
    views: [ViewBuffer; 2],
    sampler: wgpu::Sampler,
}

impl Shadows {
    fn new(device: &wgpu::Device) -> Self {
        let size = (SHADOW_PIXELS, SHADOW_PIXELS);
        let texture = gpu::create_target(device, "shadows", size, 2, DEPTH_FORMAT);
        Self {
            maps: texture.create_view(&Default::default()),
            layers: [0, 1].map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            }),
            views: [0, 1].map(|_| ViewBuffer::new(device)),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::GreaterEqual),
                ..Default::default()
            }),
        }
    }
}

/// From positions relative to `corner` to a shadow map centered on the camera.
fn shadow_matrix(sun: DVec3, camera: DVec3, corner: DVec3, size: f64) -> Mat4 {
    let right = DVec3::Y.cross(sun).normalize();
    let up = sun.cross(right).normalize();
    // Moving by whole pixels only, or the borders of shadows would shimmer.
    let pixel = 2.0 * size / SHADOW_PIXELS as f64;
    let snapped = |axis: DVec3| (camera.dot(axis) / pixel).round() * pixel - corner.dot(axis);
    let row = |axis: DVec3, scale: f64, shift: f64| (axis * scale).as_vec3().extend(shift as f32);
    let depth_scale = 0.5 / SHADOW_DEPTH as f64;
    let depth = (camera - corner).dot(sun);
    // Depth goes up toward the sun: like for the camera, bigger is closer.
    Mat4::from_cols(
        row(right, 1.0 / size, -snapped(right) / size),
        row(up, 1.0 / size, -snapped(up) / size),
        row(sun, depth_scale, 0.5 - depth * depth_scale),
        glam::Vec4::W,
    )
    .transpose()
}

/// Draws everything.
pub struct Renderer {
    pub chunks: Chunks,
    boxes: BoxPainter,
    ui: UiPainter,
    blocks: BlockTextures,
    view: ViewBuffer,
    shadows: Shadows,
    targets: Targets,
    occlusion: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    lighting: wgpu::RenderPipeline,
    aspect: f32,
    start: Instant,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
    ) -> Self {
        let blocks = BlockTextures::new(device, queue);
        let view = ViewBuffer::new(device);
        let shadows = Shadows::new(device);
        let targets = Targets::new(device, (config.width, config.height), &shadows);
        let full_screen = |label, source: &'static str, layout, format| {
            gpu::create_pipeline(
                device,
                PipelineOptions {
                    label,
                    source: source.into(),
                    vertex: "full_screen",
                    layouts: &[&view.layout, layout],
                    targets: &[Some(plain_target(format))],
                    ..Default::default()
                },
            )
        };
        let solid_layouts = [&view.layout, &blocks.layout];
        Self {
            occlusion: full_screen(
                "occlusion",
                concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/occlusion.wgsl")
                ),
                &targets.for_occlusion.0,
                OCCLUSION_FORMAT,
            ),
            blur: full_screen(
                "blur",
                concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/blur.wgsl")
                ),
                &targets.for_blur.0,
                OCCLUSION_FORMAT,
            ),
            lighting: full_screen(
                "lighting",
                concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/surfaces.wgsl"),
                    include_str!("shaders/shadow.wgsl"),
                    include_str!("shaders/lighting.wgsl")
                ),
                &targets.for_lighting.0,
                config.format,
            ),
            chunks: Chunks::new(
                device,
                &solid_layouts,
                &[&view.layout, &targets.for_lighting.0],
                config.format,
            ),
            boxes: BoxPainter::new(device, &solid_layouts),
            ui: UiPainter::new(device, queue, &blocks, config.format),
            blocks,
            view,
            shadows,
            targets,
            aspect: config.width as f32 / config.height as f32,
            start: Instant::now(),
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        self.targets = Targets::new(device, (config.width, config.height), &self.shadows);
        self.aspect = config.width as f32 / config.height as f32;
    }

    /// New parts of the map.
    pub fn paint_map(&self, queue: &wgpu::Queue, painted: Vec<(u16, Vec<[u8; 4]>)>) {
        for (layer, image) in painted {
            self.blocks.repaint(queue, layer, 0, &image);
        }
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        scene: &Scene,
    ) {
        let to_shadow = self.look_from(queue, scene);
        self.blocks.turn_dials(queue, scene.dials);
        self.boxes.prepare(device, queue, scene.boxes);
        self.ui.prepare(device, queue, scene.ui);

        for ((layer, view), to_shadow) in self
            .shadows
            .layers
            .iter()
            .zip(&self.shadows.views)
            .zip(to_shadow)
        {
            let mut pass = begin_pass(encoder, "shadows", &[], Some(clear_depth(layer)));
            pass.set_bind_group(0, &view.bindings, &[]);
            pass.set_bind_group(1, &self.blocks.bindings, &[]);
            self.chunks.draw_shadow(&mut pass, to_shadow);
            self.boxes.draw_shadow(&mut pass);
        }

        let targets = &self.targets;
        let surfaces = [&targets.colors, &targets.normals];
        let depth = Some(clear_depth(&targets.depth));
        let mut pass = begin_pass(encoder, "surfaces", &surfaces, depth);
        pass.set_bind_group(0, &self.view.bindings, &[]);
        pass.set_bind_group(1, &self.blocks.bindings, &[]);
        self.chunks.draw(&mut pass);
        self.boxes.draw(&mut pass);
        drop(pass);

        for (label, pipeline, resources, output) in [
            (
                "occlusion",
                &self.occlusion,
                &targets.for_occlusion.1,
                &targets.occlusion,
            ),
            (
                "blur",
                &self.blur,
                &targets.for_blur.1,
                &targets.smooth_occlusion,
            ),
            ("lighting", &self.lighting, &targets.for_lighting.1, target),
        ] {
            let mut pass = begin_pass(encoder, label, &[output], None);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.view.bindings, &[]);
            pass.set_bind_group(1, resources, &[]);
            pass.draw(0..3, 0..1);
        }

        // Without operations, the depth can be tested and read, but not written.
        let depth = wgpu::RenderPassDepthStencilAttachment {
            view: &targets.depth,
            depth_ops: None,
            stencil_ops: None,
        };
        let mut pass = begin_pass(encoder, "water", &[target], Some(depth));
        pass.set_bind_group(0, &self.view.bindings, &[]);
        pass.set_bind_group(1, &targets.for_lighting.1, &[]);
        self.chunks.draw_water(&mut pass);
        drop(pass);

        let mut pass = begin_pass(encoder, "ui", &[target], None);
        self.ui.draw(&mut pass, &self.blocks);
    }

    /// Tells the graphics card where we look from. Returns the matrices of the
    /// shadow maps.
    fn look_from(&mut self, queue: &wgpu::Queue, scene: &Scene) -> [Mat4; 2] {
        let camera = scene.camera;
        let corner = camera.chunk_corner();
        let chunk = (corner / CHUNK_SIZE as f64).as_ivec3();
        let to_screen = camera.matrix_for(corner, self.aspect);
        self.chunks.look_from(chunk, to_screen);

        let time = self.start.elapsed().as_secs_f64();
        let drift = DVec3::X * time * CLOUD_SPEED;
        let cloud_grid = (camera.position - drift) / CLOUD_CELL;
        let realm = Realm::at(camera.position.x as i32);
        let sky = match realm {
            Realm::Overworld => Sky::at(scene.time),
            Realm::Nether | Realm::End => Sky::none(),
        };
        let (gloom, flash) = match realm {
            Realm::Overworld => (scene.gloom, scene.flash),
            Realm::Nether | Realm::End => (0.0, 0.0),
        };
        let to_shadow = SHADOW_SIZES
            .map(|size| shadow_matrix(sky.light_direction, camera.position, corner, size));
        let view = View {
            to_screen,
            from_screen: camera.matrix_for(camera.position, self.aspect).inverse(),
            to_shadow,
            camera: (camera.position - corner).as_vec3(),
            time: (time % TIME_PERIOD) as f32,
            camera_chunk: chunk,
            under_water: scene.under_water as u32,
            cloud_grid: Vec2::new(
                cloud_grid.x.rem_euclid(CLOUD_PERIOD) as f32,
                cloud_grid.z.rem_euclid(CLOUD_PERIOD) as f32,
            ),
            altitude: camera.position.y as f32,
            daylight: sky.daylight,
            light_direction: sky.light_direction.as_vec3(),
            glow: sky.glow,
            // The clouds hide most of the sun.
            light_color: sky.light_color * (1.0 - 0.88 * gloom),
            realm: realm as u32,
            sun: sky.sun,
            night_vision: scene.night_vision as u32 as f32,
            gloom,
            flash,
            padding: [0.0; 2],
        };
        self.view.write(queue, &view);
        for (buffer, to_screen) in self.shadows.views.iter().zip(to_shadow) {
            buffer.write(queue, &View { to_screen, ..view });
        }
        to_shadow
    }
}

fn clear_depth(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            // Depth is reversed: 1 is close, 0 is infinitely far.
            load: wgpu::LoadOp::Clear(0.0),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

/// Draws over what is already in `colors`.
fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    colors: &[&wgpu::TextureView],
    depth: Option<wgpu::RenderPassDepthStencilAttachment>,
) -> wgpu::RenderPass<'a> {
    let colors: Vec<_> = colors
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &colors,
        depth_stencil_attachment: depth,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_maps_are_centered_and_steady() {
        let corner = DVec3::new(3_200_000.0, 64.0, -64.0);
        let camera = corner + DVec3::new(5.0, 6.0, 7.0);
        let sun = Sky::at(world::MORNING).light_direction;
        let block = Vec3::new(8.0, 3.0, 2.0);
        let map = |camera, point| shadow_matrix(sun, camera, corner, 36.0).project_point3(point);
        let center = map(camera, (camera - corner).as_vec3());
        assert!(center.truncate().length() < 0.001 && (center.z - 0.5).abs() < 0.001);
        let toward_sun = block + sun.as_vec3() * 10.0;
        let (low, high) = (map(camera, block), map(camera, toward_sun));
        assert!(high.z > low.z && high.truncate().distance(low.truncate()) < 1e-4);
        // Moving the camera moves the map by whole pixels.
        let moved = map(camera + DVec3::new(0.3, 0.1, 0.7), block) - map(camera, block);
        let pixels = moved.truncate() * SHADOW_PIXELS as f32 / 2.0;
        assert!(
            (pixels - pixels.round()).abs().max_element() < 0.02,
            "{pixels}"
        );
    }
}

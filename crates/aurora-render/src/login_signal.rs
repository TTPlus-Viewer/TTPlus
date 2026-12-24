//! AuroraTT's decorative login signal: one procedural GPU draw, no text layout,
//! image downloads, scene readback or per-character CPU work. This is fabricated
//! bytecode artwork; it never reads accounts, chat, logs or credentials.

use crate::pipeline_cache::CachedPipelines;
use bytemuck::{Pod, Zeroable};

const SHADER: &str = include_str!("shaders/login_signal.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    size_time: [f32; 4],
    cyan: [f32; 4],
    rose: [f32; 4],
    violet: [f32; 4],
    dark: [f32; 4],
}

impl Uniform {
    fn new(rect: egui::Rect, time: f32, colors: [egui::Color32; 4]) -> Option<Self> {
        if !rect.is_finite() || !rect.is_positive() {
            return None;
        }
        let [cyan, rose, violet, dark] = colors.map(|c| c.to_normalized_gamma_f32());
        Some(Self {
            size_time: [
                rect.width(),
                rect.height(),
                if time.is_finite() { time.rem_euclid(4096.0) } else { 0.0 },
                0.0,
            ],
            cyan,
            rose,
            violet,
            dark,
        })
    }
}

/// Paint a filled field of code and chromatic signal fragments behind the UI.
/// Pass the theme's cyan, rose, violet and dark background, in that order.
pub fn digital_signal(rect: egui::Rect, time: f32, colors: [egui::Color32; 4]) -> egui::Shape {
    let Some(uniform) = Uniform::new(rect, time, colors) else {
        return egui::Shape::Noop;
    };
    egui_wgpu::Callback::new_paint_callback(rect, Signal(uniform)).into()
}

#[derive(Clone, Copy)]
struct Format(wgpu::TextureFormat);

pub(crate) fn register(renderer: &mut egui_wgpu::Renderer, format: wgpu::TextureFormat) {
    renderer.callback_resources.insert(Format(format));
}

struct Signal(Uniform);

struct Gpu {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    binding: wgpu::BindGroup,
}

impl Gpu {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let uniform = crate::gpu_alloc::buffer_init(
            device,
            "Login digital signal",
            bytemuck::bytes_of(&Uniform::zeroed()),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Login digital signal"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Login digital signal"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Login digital signal"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Login digital signal"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline_cached(&wgpu::RenderPipelineDescriptor {
            label: Some("Login digital signal"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            uniform,
            binding,
        }
    }
}

impl egui_wgpu::CallbackTrait for Signal {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(Format(format)) = resources.get::<Format>().copied() else {
            return Vec::new();
        };
        if resources.get::<Gpu>().is_none() {
            resources.insert(Gpu::new(device, format));
        }
        if let Some(gpu) = resources.get::<Gpu>() {
            let mut uniform = self.0;
            uniform.size_time[3] = u8::from(format.is_srgb()) as f32;
            queue.write_buffer(&gpu.uniform, 0, bytemuck::bytes_of(&uniform));
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &egui_wgpu::CallbackResources) {
        if let Some(gpu) = resources.get::<Gpu>() {
            pass.set_pipeline(&gpu.pipeline);
            pass.set_bind_group(0, &gpu.binding, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_signal_shader_is_valid() {
        let module = naga::front::wgsl::parse_str(SHADER).expect("login signal parses");
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .expect("login signal validates");
        for ep in &module.entry_points {
            naga::back::spv::write_vec(
                &module,
                &info,
                &Default::default(),
                Some(&naga::back::spv::PipelineOptions {
                    shader_stage: ep.stage,
                    entry_point: ep.name.clone(),
                }),
            )
            .expect("Vulkan shader");
            naga::back::msl::write_string(
                &module,
                &info,
                &naga::back::msl::Options {
                    lang_version: (2, 4),
                    ..Default::default()
                },
                &naga::back::msl::PipelineOptions {
                    entry_point: Some((ep.stage, ep.name.clone())),
                    ..Default::default()
                },
            )
            .expect("Metal shader");
        }
    }

    #[test]
    fn login_signal_rejects_empty_viewports_and_bounds_its_clock() {
        let colors = [egui::Color32::TRANSPARENT; 4];
        assert!(Uniform::new(egui::Rect::NOTHING, 0.0, colors).is_none());
        assert!(Uniform::new(egui::Rect::EVERYTHING, 0.0, colors).is_none());
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
        let u = Uniform::new(rect, 8195.0, colors).expect("finite viewport");
        assert_eq!(u.size_time, [1920.0, 1080.0, 3.0, 0.0]);
        assert_eq!(std::mem::size_of::<Uniform>(), 80);
    }

    #[test]
    fn login_signal_callback_renders_and_animates_on_the_gpu() {
        let _gpu = crate::test_gpu::lock();
        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
            return;
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("GPU device");
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = egui_wgpu::Renderer::new(&device, format, Default::default());
        register(&mut renderer, format);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(64.0, 64.0));
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [64, 64],
            pixels_per_point: 1.0,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Login artwork test"),
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Login artwork pixels"),
            size: crate::readback::readback_size(64 * 256),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut frames = Vec::new();
        for time in [3.0, 7.0] {
            let egui::Shape::Callback(callback) = digital_signal(rect, time, [egui::Color32::WHITE; 4]) else {
                panic!("callback")
            };
            let jobs = [egui::epaint::ClippedPrimitive {
                clip_rect: rect,
                primitive: egui::epaint::Primitive::Callback(callback),
            }];
            let mut encoder = device.create_command_encoder(&Default::default());
            let mut commands = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
            {
                let mut pass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: Default::default(),
                        })],
                        ..Default::default()
                    })
                    .forget_lifetime();
                renderer.render(&mut pass, &jobs, &screen);
            }
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: None,
                    },
                },
                target.size(),
            );
            commands.push(encoder.finish());
            queue.submit(commands);
            readback.map_async(wgpu::MapMode::Read, .., |result| result.expect("artwork readback"));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU completion");
            frames.push(readback.get_mapped_range(..).expect("artwork pixels").to_vec());
            readback.unmap();
        }
        assert_ne!(frames[0], frames[1], "time changes the artwork");
        let pixels: Vec<_> = frames[0].as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert!(
            pixels.iter().max().expect("pixels") - pixels.iter().min().expect("pixels") > 30,
            "visible glyphs and gaps"
        );
    }
}

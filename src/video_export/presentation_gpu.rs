//! GPU compositing for the intro and ending screens. The static artwork (song
//! card, banner) is drawn once on the CPU into a layer; every frame is then
//! composed by one compute pass. The CPU renderer in `chart_presentation`
//! remains the fallback when no GPU is usable.

use crate::chart_presentation::{
    render::{self, cached_start_grad, draw_overlay_song_block, overlay_to_px_for_mode},
    ChartPresentationConfig, ChartResultsSummary, PresentationAnimationPreset,
    ResolvedChartMetadata,
};
use crate::render_ui::UiBitmap;
use anyhow::{Context, Result};

const SHADER: &str = r#"
struct Params {
    size: vec4<u32>,       // width, height, gradient width, gradient height
    dim: vec4<f32>,        // tint r, g, b, opacity
    grad: vec4<f32>,       // destination x, y, width, height
    bar: vec4<f32>,        // width, height, alpha, unused
    bar_color: vec4<f32>,
    mix_: vec4<f32>,       // gradient alpha, layer alpha, ending video, black fade
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read_write> frame: array<u32>;
@group(0) @binding(2) var<storage, read> layer: array<u32>;
@group(0) @binding(3) var<storage, read> video: array<u32>;
@group(0) @binding(4) var<storage, read> gradient: array<u32>;

fn texel(x: i32, y: i32) -> vec4<f32> {
    let cx = u32(clamp(x, 0, i32(p.size.z) - 1));
    let cy = u32(clamp(y, 0, i32(p.size.w) - 1));
    return unpack4x8unorm(gradient[cy * p.size.z + cx]);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let group = id.x + id.y * 32768u;
    if (group * 3u + 2u >= arrayLength(&frame)) { return; }
    // Four RGB24 pixels occupy exactly three words.
    var bytes: array<u32, 12>;
    var clip: array<u32, 12>;
    for (var w = 0u; w < 3u; w++) {
        let word = frame[group * 3u + w];
        let other = video[group * 3u + w];
        for (var b = 0u; b < 4u; b++) {
            bytes[w * 4u + b] = (word >> (8u * b)) & 255u;
            clip[w * 4u + b] = (other >> (8u * b)) & 255u;
        }
    }
    for (var k = 0u; k < 4u; k++) {
        let i = group * 4u + k;
        if (i >= p.size.x * p.size.y) { continue; }
        let x = f32(i % p.size.x) + 0.5;
        let y = f32(i / p.size.x) + 0.5;
        var c = vec3<f32>(f32(bytes[k * 3u]), f32(bytes[k * 3u + 1u]), f32(bytes[k * 3u + 2u]));
        c = mix(c, p.dim.rgb, p.dim.a);
        if (p.mix_.z > 0.5) {
            let s = vec3<f32>(f32(clip[k * 3u]), f32(clip[k * 3u + 1u]), f32(clip[k * 3u + 2u]));
            let keep = 255.0 - max(s.r, max(s.g, s.b));
            c = min(s + c * keep / 255.0, vec3<f32>(255.0));
        }
        if (p.mix_.x > 0.0) {
            let u = (x - p.grad.x) / p.grad.z;
            let v = (y - p.grad.y) / p.grad.w;
            if (u >= 0.0 && u < 1.0 && v >= 0.0 && v < 1.0) {
                let sx = u * f32(p.size.z) - 0.5;
                let sy = v * f32(p.size.w) - 0.5;
                let x0 = i32(floor(sx));
                let y0 = i32(floor(sy));
                let fx = sx - floor(sx);
                let fy = sy - floor(sy);
                let s = mix(mix(texel(x0, y0), texel(x0 + 1, y0), fx),
                            mix(texel(x0, y0 + 1), texel(x0 + 1, y0 + 1), fx), fy);
                c = mix(c, s.rgb * 255.0, s.a * p.mix_.x);
            }
        }
        if (p.mix_.y > 0.0) {
            let l = unpack4x8unorm(layer[i]);
            c = l.rgb * 255.0 * p.mix_.y + c * (1.0 - l.a * p.mix_.y);
        }
        if (x <= p.bar.x && y >= f32(p.size.y) - p.bar.y) {
            c = mix(c, p.bar_color.rgb, p.bar.z);
        }
        c = clamp(round(c * (1.0 - p.mix_.w)), vec3<f32>(0.0), vec3<f32>(255.0));
        bytes[k * 3u] = u32(c.r);
        bytes[k * 3u + 1u] = u32(c.g);
        bytes[k * 3u + 2u] = u32(c.b);
    }
    for (var w = 0u; w < 3u; w++) {
        frame[group * 3u + w] = bytes[w * 4u] | (bytes[w * 4u + 1u] << 8u)
            | (bytes[w * 4u + 2u] << 16u) | (bytes[w * 4u + 3u] << 24u);
    }
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    size: [u32; 4],
    dim: [f32; 4],
    grad: [f32; 4],
    bar: [f32; 4],
    bar_color: [f32; 4],
    mix: [f32; 4],
}

/// Draw `draw` over black and over white and recover a premultiplied RGBA layer.
fn extract_layer(width: u32, height: u32, draw: impl Fn(&mut [u8])) -> Vec<u32> {
    let bytes = width as usize * height as usize * 3;
    let mut black = vec![0u8; bytes];
    let mut white = vec![255u8; bytes];
    draw(&mut black);
    draw(&mut white);
    black
        .chunks_exact(3)
        .zip(white.chunks_exact(3))
        .map(|(b, w)| {
            let alpha = 255 - w[1].saturating_sub(b[1]);
            u32::from_le_bytes([b[0], b[1], b[2], alpha])
        })
        .collect()
}

pub(super) struct Compositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    frame: wgpu::Buffer,
    layer: wgpu::Buffer,
    video: wgpu::Buffer,
    staging: wgpu::Buffer,
    padded: Vec<u8>,
    width: u32,
    height: u32,
    gradient_size: Option<[u32; 2]>,
    /// Identifies the artwork currently held in `layer`.
    layer_key: Option<u64>,
}

impl Compositor {
    pub(super) fn new(width: u32, height: u32) -> Result<Self> {
        let descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .context("no wgpu adapter is available")?;
        anyhow::ensure!(
            adapter.get_info().device_type != wgpu::DeviceType::Cpu,
            "only a software adapter is available"
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("presentation compositor"),
            ..Default::default()
        }))
        .context("requesting wgpu device")?;
        device.set_device_lost_callback(|reason, message| {
            crate::stall_watchdog::DEVICE_LOSS.report(format!("{reason:?}: {message}"));
        });
        let pixels = width as usize * height as usize;
        // Each invocation handles the four pixels packed into three words.
        let frame_bytes = pixels.div_ceil(4) * 12;
        anyhow::ensure!(
            pixels > 0 && width <= 8192 && height <= 8192,
            "unsupported presentation size {width}x{height}"
        );
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("presentation compositor shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("presentation compositor"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = |size: usize, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let params = buffer(
            std::mem::size_of::<Params>(),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let frame = buffer(frame_bytes, storage | wgpu::BufferUsages::COPY_SRC);
        let layer = buffer(pixels * 4, storage);
        let video = buffer(frame_bytes, storage);
        let staging = buffer(
            frame_bytes,
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );
        let grad_bitmap = cached_start_grad();
        let gradient_size = grad_bitmap.map(|g| [g.width, g.height]);
        let gradient = buffer(grad_bitmap.map_or(4, |g| g.rgba.len()), storage);
        if let Some(bitmap) = grad_bitmap {
            queue.write_buffer(&gradient, 0, &bitmap.rgba);
        }
        let entries: Vec<wgpu::BindGroupEntry> = [&params, &frame, &layer, &video, &gradient]
            .iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("presentation compositor"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            anyhow::bail!("presentation compositor setup failed: {error}");
        }
        Ok(Self {
            device,
            queue,
            pipeline,
            bind_group,
            params,
            frame,
            layer,
            video,
            staging,
            padded: vec![0; frame_bytes],
            width,
            height,
            gradient_size,
            layer_key: None,
        })
    }

    fn set_layer(&mut self, key: u64, draw: impl Fn(&mut [u8])) {
        if self.layer_key != Some(key) {
            let layer = extract_layer(self.width, self.height, draw);
            self.queue
                .write_buffer(&self.layer, 0, bytemuck::cast_slice(&layer));
            self.layer_key = Some(key);
        }
    }

    /// Compose `params` over `rgb` in place.
    fn run(&mut self, rgb: &mut [u8], mut params: Params) -> Result<()> {
        params.size = [
            self.width,
            self.height,
            self.gradient_size.map_or(1, |s| s[0]),
            self.gradient_size.map_or(1, |s| s[1]),
        ];
        let len = rgb.len().min(self.padded.len());
        self.padded[..len].copy_from_slice(&rgb[..len]);
        self.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.queue.write_buffer(&self.frame, 0, &self.padded);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            let groups = (self.padded.len() / 12).div_ceil(64) as u32;
            pass.dispatch_workgroups(groups.min(512), groups.div_ceil(512), 1);
        }
        encoder.copy_buffer_to_buffer(&self.frame, 0, &self.staging, 0, self.padded.len() as u64);
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        self.staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .context("waiting for the presentation compositor")?;
        receiver
            .recv()
            .context("receiving compositor readback status")?
            .context("mapping compositor output")?;
        {
            let mapped = self
                .staging
                .slice(..)
                .get_mapped_range()
                .context("reading compositor output")?;
            rgb[..len].copy_from_slice(&mapped[..len]);
        }
        self.staging.unmap();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn intro_frame(
        &mut self,
        rgb: &mut [u8],
        config: &ChartPresentationConfig,
        metadata: &ResolvedChartMetadata,
        jacket: Option<&UiBitmap>,
        local_seconds: f64,
        total_seconds: f64,
    ) -> Result<()> {
        anyhow::ensure!(self.gradient_size.is_some(), "sweep artwork is missing");
        let (width, height) = (self.width, self.height);
        let object_seconds = render::intro_object_seconds(local_seconds, total_seconds);
        let preset = config.style.animation_preset;
        let animated = preset != PresentationAnimationPreset::None;
        let entry = if animated {
            render::intro_exit_opacity(object_seconds)
        } else {
            1.0
        };
        let reference = render::OVERLAY_INTRO_DURATION_SECS;
        // Only the slide preset moves the card, and only at the start.
        let card_time = if preset == PresentationAnimationPreset::Slide {
            object_seconds.min(1.85)
        } else {
            reference
        };
        self.set_layer(card_time.to_bits(), |buffer| {
            draw_overlay_song_block(
                buffer, width, height, config, metadata, jacket, card_time, reference, 1.0, true,
            )
        });
        let mut params = Params::default();
        let bg = config.style.background_color;
        params.dim = [
            f32::from(bg[0]),
            f32::from(bg[1]),
            f32::from(bg[2]),
            (0.80 * entry) as f32,
        ];
        if let Some(offset) = render::intro_sweep_y_offset(object_seconds) {
            let center = overlay_to_px_for_mode(0.0, offset, width, height, config.aspect_mode);
            let size = [f64::from(width) * 1.5, f64::from(height) * 1.5];
            params.grad = [
                (center[0] - size[0] * 0.5) as f32,
                (center[1] - size[1] * 0.5) as f32,
                size[0] as f32,
                size[1] as f32,
            ];
            params.mix[0] = (0.10 * entry) as f32;
        }
        params.mix[1] = entry as f32;
        let progress = (local_seconds / total_seconds.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
        let accent = config.style.accent_color;
        params.bar = [
            (f64::from(width) * progress) as f32,
            (f64::from(height) / 1080.0 * 4.0).max(2.0) as f32,
            (210.0 * entry / 255.0) as f32,
            0.0,
        ];
        params.bar_color = [
            f32::from(accent[0]),
            f32::from(accent[1]),
            f32::from(accent[2]),
            0.0,
        ];
        if animated {
            params.mix[3] = render::intro_black_fade_opacity(object_seconds) as f32;
        }
        self.run(rgb, params)
    }

    /// One ALL PERFECT ending frame: dimmed gameplay, the ending video, then the
    /// final fade to black.
    pub(super) fn ending_video_frame(
        &mut self,
        rgb: &mut [u8],
        video_rgb: &[u8],
        frame_index: u64,
        fps: u32,
        total_seconds: f64,
        transition_seconds: f64,
    ) -> Result<()> {
        let output_seconds = frame_index as f64 / f64::from(fps.max(1));
        let local_seconds = output_seconds / render::ending_time_scale(total_seconds);
        if local_seconds >= render::OVERLAY_ENDING_HOLD_END_SECS - 1e-9 {
            rgb.fill(0);
            return Ok(());
        }
        let dim =
            0.5 * render::transition_alpha(output_seconds, total_seconds, transition_seconds, true);
        let len = video_rgb.len().min(self.padded.len());
        self.padded[..len].copy_from_slice(&video_rgb[..len]);
        self.queue.write_buffer(&self.video, 0, &self.padded);
        let mut params = Params::default();
        params.dim = [0.0, 0.0, 0.0, dim as f32];
        params.mix[2] = 1.0;
        params.mix[3] = render::ending_black_fade_opacity(local_seconds) as f32;
        self.run(rgb, params)
    }

    /// The banner shown when there is no ending video.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn results_frame(
        &mut self,
        rgb: &mut [u8],
        config: &ChartPresentationConfig,
        metadata: &ResolvedChartMetadata,
        results: &ChartResultsSummary,
        jacket: Option<&UiBitmap>,
        local_seconds: f64,
        total_seconds: f64,
    ) -> Result<()> {
        let (width, height) = (self.width, self.height);
        // The banner stops changing after its 0.35 s entry.
        let time = local_seconds.min(0.35);
        self.set_layer(time.to_bits() ^ 1, |buffer| {
            render::render_results_frame_with_video(
                buffer,
                width,
                height,
                config,
                metadata,
                results,
                jacket,
                time,
                total_seconds,
                false,
            )
        });
        let mut params = Params::default();
        params.mix[1] = 1.0;
        self.run(rgb, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_extraction_recovers_opaque_clear_and_partial_pixels() {
        let layer = extract_layer(3, 1, |rgb| {
            rgb[0..3].copy_from_slice(&[10, 20, 30]);
            for channel in &mut rgb[6..9] {
                *channel = ((u16::from(*channel) + 100) / 2) as u8;
            }
        });
        assert_eq!(layer[0].to_le_bytes(), [10, 20, 30, 255]);
        assert_eq!(layer[1].to_le_bytes()[3], 0);
        assert!(layer[2].to_le_bytes()[3].abs_diff(128) <= 1);
    }

    #[test]
    fn ending_video_frame_matches_the_cpu_timeline() {
        let (width, height) = (16u32, 8u32);
        let Ok(mut compositor) = Compositor::new(width, height) else {
            eprintln!("skipping: no hardware adapter");
            return;
        };
        let base: Vec<u8> = (0..width * height * 3).map(|i| (i % 251) as u8).collect();
        let video: Vec<u8> = (0..width * height * 3).map(|i| (i % 97) as u8).collect();
        let mut cpu = base.clone();
        render::render_ap_ending_timeline_frame_with_transition(&mut cpu, &video, 10, 60, 5.0, 0.0);
        let mut gpu = base;
        compositor
            .ending_video_frame(&mut gpu, &video, 10, 60, 5.0, 0.0)
            .unwrap();
        let worst = cpu.iter().zip(&gpu).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(worst.unwrap() <= 6, "worst channel difference {worst:?}");
    }
}

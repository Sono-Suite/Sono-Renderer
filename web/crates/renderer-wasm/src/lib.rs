#[cfg(target_arch = "wasm32")]
mod chunked_alloc;

use renderer_core::{BrowserRenderer, FramePacket};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct RendererSession {
    renderer: BrowserRenderer,
    last_packet: Option<FramePacket>,
    gpu_instance_data: Vec<f32>,
    width: u32,
    height: u32,
}

#[wasm_bindgen]
impl RendererSession {
    pub fn chart_end_evidence_json(&self, width: u32, height: u32) -> Result<String, JsValue> {
        serde_json::to_string(
            &self
                .renderer
                .chart_end_evidence(width, height)
                .map_err(js_error)?,
        )
        .map_err(js_error)
    }
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            renderer: BrowserRenderer::new(),
            last_packet: None,
            gpu_instance_data: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    pub fn load_engine(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_engine(bytes).map_err(js_error)
    }

    pub fn load_next_sekai_skin(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_next_sekai_skin(bytes).map_err(js_error)
    }

    /// Keep the bundled Next SEKAI defaults archive, and the bundled Next SEKAI engine (`engine_bytes`)
    /// whose default names it uses, for categories chosen as "Next SEKAI default".
    pub fn load_next_sekai_defaults(&mut self, bytes: &[u8], engine_bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_next_sekai_defaults(bytes, engine_bytes).map_err(js_error)
    }

    pub fn load_level(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_level(bytes).map_err(js_error)
    }

    pub fn load_resources(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_resources(bytes).map_err(js_error)
    }

    pub fn set_diagnostics_enabled(&mut self, enabled: bool) {
        self.renderer.set_diagnostics_enabled(enabled);
    }

    pub fn set_watermark_enabled(&mut self, enabled: bool) -> Result<(), JsValue> {
        self.renderer.set_watermark_enabled(enabled).map_err(js_error)
    }

    /// Store a PNG watermark image (1..=4096 px, at most 8 MiB) under `id`; replaces any earlier image with that id.
    pub fn insert_watermark_asset(&mut self, id: &str, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.insert_watermark_asset(id, bytes).map_err(js_error)
    }

    /// Drop a watermark image. Refused while the moving watermark draws it.
    pub fn remove_watermark_asset(&mut self, id: &str) -> Result<(), JsValue> {
        self.renderer.remove_watermark_asset(id).map_err(js_error)
    }

    /// Profile document (desktop format, schema 1) for a `WatermarkConfig` JSON document. Stateless.
    pub fn watermark_profile_json(&self, config_json: &str) -> Result<String, JsValue> {
        renderer_core::watermark::profile_json_from_config_json(config_json).map_err(js_error)
    }

    /// `WatermarkConfig` JSON for a profile document; validates format and schema. Stateless.
    pub fn watermark_config_json_from_profile(&self, bytes: &[u8]) -> Result<String, JsValue> {
        renderer_core::watermark::config_json_from_profile_json(bytes).map_err(js_error)
    }

    /// Select `default`, `custom_with_default`, `custom_only`, or `none`.
    pub fn set_watermark_mode(&mut self, mode: &str) -> Result<(), JsValue> {
        self.renderer.set_watermark_mode(mode).map_err(js_error)
    }

    pub fn load_resources_with_skin_name(
        &mut self,
        bytes: &[u8],
        skin_name: &str,
    ) -> Result<(), JsValue> {
        self.renderer
            .load_resources_with_skin_name(bytes, (!skin_name.is_empty()).then_some(skin_name))
            .map_err(js_error)
    }

    /// Load a custom archive with one choice per category. Each value is "" (engine
    /// default), "none" (load nothing; the skin rejects it), or an item name.
    pub fn load_resources_with_selection(
        &mut self,
        bytes: &[u8],
        skin: &str,
        background: &str,
        effect: &str,
        particle: &str,
    ) -> Result<(), JsValue> {
        self.renderer
            .load_resources_with_selection(bytes, skin, background, effect, particle)
            .map_err(js_error)
    }

    /// Engine metadata default names per category as a JSON object.
    pub fn engine_resource_defaults_json(&self) -> Result<String, JsValue> {
        self.renderer
            .engine_resource_defaults_json()
            .map_err(js_error)
    }

    pub fn set_mv_frame_rgba(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        brightness_percent: f64,
    ) -> Result<(), JsValue> {
        self.renderer
            .set_mv_frame_rgba(width, height, rgba, brightness_percent)
            .map_err(js_error)
    }

    pub fn set_mv_frame_metadata(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        self.renderer
            .set_mv_frame_metadata(width, height)
            .map_err(js_error)
    }

    pub fn disable_mv(&mut self) {
        self.renderer.disable_mv();
        self.last_packet = None;
    }

    /// Keep the frame now held as the place to come back to.
    pub fn save_resume_point(&mut self) -> Result<bool, JsValue> {
        self.renderer.save_resume_point().map_err(js_error)
    }

    pub fn clear_mv_frame(&mut self) {
        self.renderer.clear_mv_frame();
    }

    pub fn set_mv_follow_runtime_background(&mut self, enabled: bool) -> Result<(), JsValue> {
        self.renderer
            .set_mv_follow_runtime_background(enabled)
            .map_err(js_error)
    }

    pub fn load_presentation(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer.load_presentation(bytes).map_err(js_error)
    }

    pub fn set_presentation_options(
        &mut self,
        enabled: bool,
        animate_score: bool,
        duration: f64,
    ) -> Result<(), JsValue> {
        self.renderer
            .set_presentation_options(enabled, animate_score, duration)
            .map_err(js_error)
    }

    /// Install the Noto Sans JP font used by chart intro/results text (wasm builds only).
    pub fn set_chart_font(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.renderer
            .set_chart_font(bytes.to_vec())
            .map_err(js_error)
    }

    pub fn set_chart_presentation_json(&mut self, json: &str) -> Result<(), JsValue> {
        self.renderer
            .set_chart_presentation_json(json)
            .map_err(js_error)
    }

    /// Render an intro or results stage frame; `stage` is `intro` or `results`.
    pub fn render_chart_stage_rgb(
        &self,
        stage: &str,
        width: u32,
        height: u32,
        local_seconds: f64,
        total_seconds: f64,
        base: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, JsValue> {
        self.renderer
            .render_chart_stage_rgb(
                stage,
                width,
                height,
                local_seconds,
                total_seconds,
                base.as_deref(),
            )
            .map_err(js_error)
    }

    pub fn set_watermark_config_json(&mut self, json: &str) -> Result<(), JsValue> {
        self.renderer
            .set_watermark_config_json(json)
            .map_err(js_error)
    }

    pub fn presentation_state_json(&self) -> Result<String, JsValue> {
        let state = self.last_packet.as_ref().and_then(|p| p.ui_state.as_ref());
        serde_json::to_string(&state.map(|s| serde_json::json!({ "gameplay": s.gameplay, "time": s.time, "progress": s.progress, "scoring_status": s.scoring_status, "diagnostics": s.scoring_details }))).map_err(js_error)
    }

    pub fn composite_presentation(&self, pixels: &[u8]) -> Result<Vec<u8>, JsValue> {
        let mut pixels = pixels.to_vec();
        let packet = self
            .last_packet
            .as_ref()
            .ok_or_else(|| JsValue::from_str("evaluate a frame first"))?;
        self.renderer
            .composite_presentation(packet, self.width, self.height, &mut pixels)
            .map_err(js_error)?;
        Ok(pixels)
    }

    pub fn gpu_frame_json(&self) -> Result<String, JsValue> {
        let packet = self
            .last_packet
            .as_ref()
            .ok_or_else(|| JsValue::from_str("evaluate a frame first"))?;
        serde_json::to_string(
            &self
                .renderer
                .prepare_gpu(packet, self.width, self.height)
                .map_err(js_error)?,
        )
        .map_err(js_error)
    }

    pub fn gpu_frame_binary_json(&mut self) -> Result<String, JsValue> {
        let packet = self
            .last_packet
            .as_ref()
            .ok_or_else(|| JsValue::from_str("evaluate a frame first"))?;
        let frame = self
            .renderer
            .prepare_gpu(packet, self.width, self.height)
            .map_err(js_error)?;
        self.gpu_instance_data.clear();
        let mut batches: Vec<[u32; 4]> = Vec::new();
        for (index, draw) in frame.draws.iter().enumerate() {
            if draw.params.len() != 36 {
                return Err(JsValue::from_str("prepared GPU draw has invalid stride"));
            }
            self.gpu_instance_data.extend_from_slice(&draw.params);
            if let Some(last) = batches
                .last_mut()
                .filter(|batch| batch[0] == draw.texture && batch[3] == draw.blend_mode)
            {
                last[2] += 1;
            } else {
                batches.push([draw.texture, index as u32, 1, draw.blend_mode]);
            }
        }
        serde_json::to_string(&serde_json::json!({
            "width": frame.width,
            "height": frame.height,
            "base": frame.base,
            "after_background_ui": frame.after_background_ui,
            "after_background_end_draw": frame.after_background_end_draw,
            "ui": frame.ui,
            "batches": batches,
        }))
        .map_err(js_error)
    }

    pub fn gpu_instance_data_ptr(&self) -> u32 {
        self.gpu_instance_data.as_ptr() as usize as u32
    }
    pub fn gpu_instance_data_len(&self) -> u32 {
        self.gpu_instance_data.len() as u32
    }

    pub fn texture_info_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.renderer.texture_info().map_err(js_error)?).map_err(js_error)
    }

    pub fn texture_bytes(&self, id: u32) -> Result<Vec<u8>, JsValue> {
        self.renderer
            .texture_bytes(id)
            .map(<[u8]>::to_vec)
            .map_err(js_error)
    }

    pub fn reset(&mut self) {
        self.renderer.reset();
        self.last_packet = None;
    }

    pub fn bgm_offset_seconds(&self) -> f64 {
        self.renderer.bgm_offset()
    }

    pub fn engine_configuration_json(&self) -> Result<String, JsValue> {
        self.renderer.engine_configuration_json().map_err(js_error)
    }

    pub fn set_engine_option_overrides_json(
        &mut self,
        overrides_json: &str,
    ) -> Result<(), JsValue> {
        let overrides: Vec<(usize, f64)> =
            serde_json::from_str(overrides_json).map_err(js_error)?;
        self.renderer
            .set_engine_option_overrides(overrides)
            .map_err(js_error)
    }

    pub fn render_frame(
        &mut self,
        frame_index: u32,
        fps: u32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, JsValue> {
        self.evaluate_frame(frame_index, fps, width, height)?;
        self.rasterize_last_frame()
    }

    pub fn evaluate_frame(
        &mut self,
        frame_index: u32,
        fps: u32,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.last_packet = None;
        let packet = self
            .renderer
            .evaluate_frame(frame_index, fps, width, height)
            .map_err(js_error_chain)?;
        self.width = width;
        self.height = height;
        self.last_packet = Some(packet);
        Ok(())
    }

    pub fn evaluate_frame_at_time(
        &mut self,
        frame_index: u32,
        time_seconds: f64,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.last_packet = None;
        let packet = self
            .renderer
            .evaluate_frame_at_time(frame_index, time_seconds, width, height)
            .map_err(js_error_chain)?;
        self.width = width;
        self.height = height;
        self.last_packet = Some(packet);
        Ok(())
    }

    pub fn rasterize_last_frame(&self) -> Result<Vec<u8>, JsValue> {
        let packet = self
            .last_packet
            .as_ref()
            .ok_or_else(|| JsValue::from_str("evaluate a frame first"))?;
        self.renderer
            .rasterize_packet(packet, self.width, self.height)
            .map_err(js_error)
    }

    pub fn frame_summary_json(&self) -> Result<String, JsValue> {
        let summary = self
            .renderer
            .last_summary()
            .ok_or_else(|| JsValue::from_str("no frame has been rendered"))?;
        serde_json::to_string(summary).map_err(js_error)
    }

    pub fn frame_audio_events_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.renderer.last_audio_events()).map_err(js_error)
    }

    pub fn frame_scheduled_life_changes_json(&self) -> Result<String, JsValue> {
        let packet = self
            .last_packet
            .as_ref()
            .ok_or_else(|| JsValue::from_str("evaluate a frame first"))?;
        serde_json::to_string(&packet.report.scheduled_life_changes).map_err(js_error)
    }

    pub fn effect_clip_bindings_json(&self) -> Result<String, JsValue> {
        let bindings = self.renderer.effect_clip_bindings().map_err(js_error)?;
        serde_json::to_string(&bindings).map_err(js_error)
    }

    pub fn effect_clip_bytes(&self, name: &str) -> Result<Vec<u8>, JsValue> {
        self.renderer
            .effect_clip_bytes(name)
            .map_err(js_error)?
            .map(<[u8]>::to_vec)
            .ok_or_else(|| JsValue::from_str("effect clip audio is unavailable"))
    }
}

// Compiled code exists only on WebAssembly.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl RendererSession {
    /// Experimental compiled chart logic. `jit_compile` produces the module for
    /// the loaded engine; the host instantiates it and installs each callback.
    pub fn jit_compile(&self) -> Vec<u8> {
        self.renderer.jit_module().unwrap_or_default()
    }

    /// Changes with the engine; code compiled for an earlier one is refused.
    pub fn jit_generation(&self) -> u32 {
        renderer_core::jit::generation()
    }

    /// `[context address, draw argument offset, evaluation limit]`.
    pub fn jit_context(&self) -> Vec<u32> {
        let (address, draw_offset) = renderer_core::jit::context_address();
        vec![address, draw_offset, renderer_core::jit::EVALUATION_LIMIT]
    }

    pub fn jit_install(&self, generation: u32, entry: u32, table_index: u32) -> bool {
        renderer_core::jit::install(generation, entry, table_index)
    }

    /// Return every callback to the interpreter.
    pub fn jit_reset(&self) {
        renderer_core::jit::reset();
    }
}

impl Default for RendererSession {
    fn default() -> Self {
        Self::new()
    }
}

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn js_error_chain(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&format!("{error:#}"))
}

#[cfg(feature = "pjsekai-background")]
#[wasm_bindgen]
impl RendererSession {
    /// Generate the opt-in jacket background from the four bundled PNG assets and a
    /// square PNG or JPEG jacket, then use it as the background image.
    pub fn set_pjsekai_background(
        &mut self,
        base: &[u8],
        side_mask: &[u8],
        mask: &[u8],
        frame: &[u8],
        jacket: &[u8],
    ) -> Result<(), JsValue> {
        let assets = renderer_core::background_gen::BackgroundAssetBytes {
            base,
            side_mask,
            mask,
            frame,
        };
        self.renderer
            .set_pjsekai_background(assets, jacket)
            .map_err(js_error)
    }

    /// Generate the v3 (new UI) jacket background from the seven bundled v3 PNG layers
    /// (base, side cover, side mask, centre cover, centre mask, windows, bottom) and a
    /// square PNG or JPEG jacket, then use it as the background image.
    pub fn set_pjsekai_background_v3(
        &mut self,
        base: &[u8],
        side_cover: &[u8],
        side_mask: &[u8],
        center_cover: &[u8],
        center_mask: &[u8],
        windows: &[u8],
        bottom: &[u8],
        jacket: &[u8],
    ) -> Result<(), JsValue> {
        let assets = renderer_core::background_gen::BackgroundV3AssetBytes {
            base,
            side_cover,
            side_mask,
            center_cover,
            center_mask,
            windows,
            bottom,
        };
        self.renderer
            .set_pjsekai_background_v3(assets, jacket)
            .map_err(js_error)
    }
}

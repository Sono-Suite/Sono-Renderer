use super::*;

impl Desktop {
    pub(super) fn experiments_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Experiments");
        ui.label("Opt-in experimental features. All experimental flags default to off unless explicitly enabled.");

        ui.separator();
        ui.heading("EXPERIMENTAL — Application Interface (Restart required)");
        self.experimental_interface_settings_ui(ui);

        ui.separator();
        ui.heading("EXPERIMENTAL — Rendering & Export (Session rebuild)");
        ui.checkbox(
            &mut self.config.experimental_vm_enabled,
            "Enable experimental Watch VM extensions",
        );
        if self.config.experimental_vm_enabled {
            ui.weak("Non-standard Watch extensions and additive particle blending may be active for opting-in engines. Strict mode remains unchanged.");
        }
        ui.checkbox(
            &mut self.config.packed_gpu_readback,
            "Enable packed GPU readback (NVIDIA Vulkan only)",
        );
        ui.weak("Uses packed RGB GPU readback when supported on NVIDIA Vulkan adapters; falls back cleanly otherwise.");
        ui.checkbox(
            &mut self.config.ffmpeg_filter_threads,
            "Enable multithreaded FFmpeg filter graphs",
        );
        ui.weak("Applies only on the FFmpeg fallback encoding path.");

        ui.separator();
        ui.heading("EXPERIMENTAL — Replay Touch Overlay (Hot update, default off)");
        ui.checkbox(
            &mut self.config.replay_touch.enabled,
            "Show replay touch overlay",
        );
        ui.weak("Renders genuinely recorded Sonolus 1.1.5 touches only. Touch points are never fabricated from note locations.");
        ui.add_enabled_ui(self.config.replay_touch.enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label("Opacity");
                ui.add(
                    egui::Slider::new(&mut self.config.replay_touch.opacity, 0.0..=1.0)
                        .step_by(0.01),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Radius (px)");
                ui.add(
                    egui::DragValue::new(&mut self.config.replay_touch.radius)
                        .speed(0.5)
                        .range(1.0..=256.0),
                );
                ui.label("Thickness (px)");
                ui.add(
                    egui::DragValue::new(&mut self.config.replay_touch.thickness)
                        .speed(0.25)
                        .range(0.5..=64.0),
                );
            });
        });

        ui.separator();
        ui.heading("ULTRA EXPERIMENTAL — Arbitrary Aspect-Ratio Auto-Scaling");
        ui.colored_label(
            egui::Color32::from_rgb(245, 190, 90),
            "ULTRA EXPERIMENTAL — Arbitrary aspect-ratio auto-scaling may produce visual inconsistencies.",
        );
        ui.weak("Standard 16:9 stays the default across desktop and browser exports. Arbitrary aspect scaling is configured via the browser frontend `AspectMode` contract.");

        ui.separator();
        if ui
            .button("Reset experimental settings to defaults")
            .clicked()
        {
            let defaults = RenderConfig::default();
            self.config.experimental_vm_enabled = defaults.experimental_vm_enabled;
            self.config.packed_gpu_readback = defaults.packed_gpu_readback;
            self.config.ffmpeg_filter_threads = defaults.ffmpeg_filter_threads;
            self.config.replay_touch = defaults.replay_touch;
        }
    }
}

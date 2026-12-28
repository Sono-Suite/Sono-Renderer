use super::*;

impl Desktop {
    pub(super) fn experiments_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Experiments");
        ui.label("Opt-in experimental features default to off. Legacy performance toggles (packed GPU readback and multithreaded FFmpeg filter graphs) default to on for compatibility.");

        ui.separator();
        ui.heading("EXPERIMENTAL — Application Interface (Restart required)");
        self.experimental_interface_settings_ui(ui);

        ui.separator();
        ui.heading("EXPERIMENTAL — Rendering & Export (Session rebuild)");
        ui.checkbox(
            &mut self.config.experimental_vm_enabled,
            "Enable experimental Watch VM extensions",
        )
        .on_hover_text(EXPERIMENTAL_VM_SHARED_SETTING_HINT);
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
        ui.horizontal(|ui| {
            ui.label("Replay file");
            let current = self
                .config
                .replay_touch
                .replay_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "no replay file".to_owned());
            ui.monospace(current);
            if ui.button("Choose replay file…").clicked() {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Choose Sonolus replay data (gzip JSON)")
                    .add_filter("Sonolus replay data", &["gz"])
                    .add_filter("All files", &["*"]);
                if let Some(parent) = self.parent.as_deref() {
                    dialog = dialog.set_parent(parent);
                }
                if let Some(path) = dialog.pick_file() {
                    self.config.replay_touch.replay_path = Some(path);
                }
            }
            let has_path = self.config.replay_touch.replay_path.is_some();
            if ui
                .add_enabled(has_path, egui::Button::new("Clear replay file"))
                .clicked()
            {
                self.config.replay_touch.replay_path = None;
            }
        });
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
        ui.horizontal(|ui| {
            use crate::chart_presentation::AspectMode;
            ui.label("Aspect Mode");
            let aspect_label = match self.config.presentation.aspect_mode {
                AspectMode::SixteenNine => "16:9",
                AspectMode::FourThree => "4:3 (EXPERIMENTAL)",
                AspectMode::Auto => "Auto-Scaling (ULTRA EXPERIMENTAL)",
            };
            egui::ComboBox::from_id_salt("experiments_aspect_mode")
                .selected_text(aspect_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.config.presentation.aspect_mode,
                        AspectMode::SixteenNine,
                        "16:9",
                    );
                    ui.selectable_value(
                        &mut self.config.presentation.aspect_mode,
                        AspectMode::FourThree,
                        "4:3 (EXPERIMENTAL)",
                    );
                    ui.selectable_value(
                        &mut self.config.presentation.aspect_mode,
                        AspectMode::Auto,
                        "Auto-Scaling (ULTRA EXPERIMENTAL)",
                    );
                });
        });
        if self.config.presentation.aspect_mode == crate::chart_presentation::AspectMode::Auto {
            ui.colored_label(
                egui::Color32::from_rgb(245, 190, 90),
                crate::chart_presentation::AUTO_SCALING_WARNING,
            );
        }
        ui.weak("Standard 16:9 stays the default across desktop and browser exports.");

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
            self.config.presentation.aspect_mode = defaults.presentation.aspect_mode;
        }
    }
}

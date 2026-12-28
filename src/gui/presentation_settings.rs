use super::*;

impl Desktop {
    pub(super) fn presentation_settings(&mut self, ui: &mut egui::Ui) {
        use crate::chart_presentation::{
            ChartResultsSummary, PresentationAnimationPreset, ResultDataMode, ResultDataSource,
            MAX_FONT_SIZE, MAX_STAGE_DURATION_SECONDS, MIN_FONT_SIZE,
        };
        use std::hash::{Hash, Hasher};

        fn opt_text_row(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) {
            ui.horizontal(|ui| {
                ui.label(label);
                let mut buf = value.clone().unwrap_or_default();
                if ui.text_edit_singleline(&mut buf).changed() {
                    let trimmed = buf.trim();
                    *value = if trimmed.is_empty() { None } else { Some(buf) };
                }
            });
        }

        ui.heading("Chart Presentation (Intro & Results — EXPERIMENTAL)");
        ui.label("Optional experimental pre-chart intro card and post-chart results screen. Disabled by default so existing exports remain bit-identical.");
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut self.config.presentation.enabled,
                "Enable chart presentation (intro & results)",
            );
            ui.checkbox(
                &mut self.config.presentation.only_on_full_chart,
                "Full chart only",
            );
        });

        ui.checkbox(
            &mut self.config.presentation.auto_play_badge,
            "Show AUTO-PLAY badge on gameplay (off by default; fades in and out)",
        );

        ui.add_enabled_ui(self.config.presentation.enabled, |ui| {
            ui.separator();
            ui.heading("Metadata overrides");
            ui.weak("Leave blank to inherit values from the chart's item.json metadata.");
            opt_text_row(
                ui,
                "Title",
                &mut self.config.presentation.metadata_overrides.title,
            );
            opt_text_row(
                ui,
                "Artists / composer",
                &mut self.config.presentation.metadata_overrides.artists,
            );
            opt_text_row(
                ui,
                "Chart author",
                &mut self.config.presentation.metadata_overrides.author,
            );
            opt_text_row(
                ui,
                "Difficulty",
                &mut self.config.presentation.metadata_overrides.difficulty,
            );
            opt_text_row(
                ui,
                "Level",
                &mut self.config.presentation.metadata_overrides.level,
            );
            opt_text_row(
                ui,
                "Subtitle",
                &mut self.config.presentation.metadata_overrides.subtitle,
            );
            ui.horizontal(|ui| {
                ui.label("Jacket artwork");
                let cover_label = self
                    .config
                    .presentation
                    .metadata_overrides
                    .cover_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "(auto from chart package)".to_owned());
                ui.weak(cover_label);
                if ui.button("Choose...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                        .pick_file()
                    {
                        self.config.presentation.metadata_overrides.cover_path = Some(path);
                    }
                }
                if self
                    .config
                    .presentation
                    .metadata_overrides
                    .cover_path
                    .is_some()
                    && ui.button("Clear").clicked()
                {
                    self.config.presentation.metadata_overrides.cover_path = None;
                }
            });

            ui.separator();
            ui.heading("Shared style");
            ui.horizontal(|ui| {
                ui.label("Animation preset");
                let preset_label = match self.config.presentation.style.animation_preset {
                    PresentationAnimationPreset::Fade => "Fade",
                    PresentationAnimationPreset::Slide => "Slide",
                    PresentationAnimationPreset::None => "None",
                };
                egui::ComboBox::from_id_salt("presentation_animation_preset")
                    .selected_text(preset_label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.config.presentation.style.animation_preset,
                            PresentationAnimationPreset::Fade,
                            "Fade",
                        );
                        ui.selectable_value(
                            &mut self.config.presentation.style.animation_preset,
                            PresentationAnimationPreset::Slide,
                            "Slide",
                        );
                        ui.selectable_value(
                            &mut self.config.presentation.style.animation_preset,
                            PresentationAnimationPreset::None,
                            "None",
                        );
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Font size");
                ui.add(
                    egui::Slider::new(
                        &mut self.config.presentation.style.font_size,
                        MIN_FONT_SIZE..=MAX_FONT_SIZE,
                    )
                    .suffix(" px"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Background");
                ui.color_edit_button_srgba_unmultiplied(
                    &mut self.config.presentation.style.background_color,
                );
                ui.label("Accent");
                ui.color_edit_button_srgba_unmultiplied(
                    &mut self.config.presentation.style.accent_color,
                );
                ui.label("Text");
                ui.color_edit_button_srgba_unmultiplied(
                    &mut self.config.presentation.style.text_color,
                );
            });

            ui.separator();
            ui.heading("Intro screen");
            ui.checkbox(&mut self.config.presentation.intro_enabled, "Enable intro");
            ui.add_enabled_ui(self.config.presentation.intro_enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Duration (s)");
                    ui.add(
                        egui::DragValue::new(&mut self.config.presentation.intro.duration_seconds)
                            .speed(0.1)
                            .range(0.0..=MAX_STAGE_DURATION_SECONDS),
                    );
                    if self.config.presentation.intro.transition_seconds
                        > self.config.presentation.intro.duration_seconds
                    {
                        self.config.presentation.intro.transition_seconds =
                            self.config.presentation.intro.duration_seconds;
                    }
                    ui.label("Transition / fade-out (s)");
                    ui.add(
                        egui::DragValue::new(
                            &mut self.config.presentation.intro.transition_seconds,
                        )
                        .speed(0.05)
                        .range(0.0..=self.config.presentation.intro.duration_seconds),
                    );
                });
            });

            ui.separator();
            ui.heading("Results screen");
            ui.checkbox(
                &mut self.config.presentation.results_enabled,
                "Enable results",
            );
            ui.add_enabled_ui(self.config.presentation.results_enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Duration (s)");
                    ui.add(
                        egui::DragValue::new(
                            &mut self.config.presentation.results.duration_seconds,
                        )
                        .speed(0.1)
                        .range(0.0..=MAX_STAGE_DURATION_SECONDS),
                    );
                    if self.config.presentation.results.transition_seconds
                        > self.config.presentation.results.duration_seconds
                    {
                        self.config.presentation.results.transition_seconds =
                            self.config.presentation.results.duration_seconds;
                    }
                    ui.label("Transition / fade-in (s)");
                    ui.add(
                        egui::DragValue::new(
                            &mut self.config.presentation.results.transition_seconds,
                        )
                        .speed(0.05)
                        .range(0.0..=self.config.presentation.results.duration_seconds),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Data source");
                    let source_label = match self.config.presentation.results_source {
                        ResultDataMode::Auto => "Auto",
                        ResultDataMode::AutoplayForecast => "Autoplay forecast",
                        ResultDataMode::Manual => "Manual",
                    };
                    egui::ComboBox::from_id_salt("presentation_results_source")
                        .selected_text(source_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.config.presentation.results_source,
                                ResultDataMode::Auto,
                                "Auto",
                            );
                            ui.selectable_value(
                                &mut self.config.presentation.results_source,
                                ResultDataMode::AutoplayForecast,
                                "Autoplay forecast",
                            );
                            ui.selectable_value(
                                &mut self.config.presentation.results_source,
                                ResultDataMode::Manual,
                                "Manual",
                            );
                        });
                });
                if self.config.presentation.results_source == ResultDataMode::Manual {
                    let manual = self.config.presentation.manual_results.get_or_insert(
                        ChartResultsSummary {
                            source: ResultDataSource::ManualOverride,
                            score: 1_000_000,
                            perfect: 0,
                            great: 0,
                            good: 0,
                            bad: 0,
                            miss: 0,
                            max_combo: 0,
                            is_all_perfect: false,
                            is_full_combo: false,
                            potentially_incomplete: false,
                        },
                    );
                    manual.source = ResultDataSource::ManualOverride;
                    ui.horizontal(|ui| {
                        ui.label("Score");
                        ui.add(egui::DragValue::new(&mut manual.score));
                        ui.label("Max combo");
                        ui.add(egui::DragValue::new(&mut manual.max_combo));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Perfect");
                        ui.add(egui::DragValue::new(&mut manual.perfect));
                        ui.label("Great");
                        ui.add(egui::DragValue::new(&mut manual.great));
                        ui.label("Good");
                        ui.add(egui::DragValue::new(&mut manual.good));
                        ui.label("Bad");
                        ui.add(egui::DragValue::new(&mut manual.bad));
                        ui.label("Miss");
                        ui.add(egui::DragValue::new(&mut manual.miss));
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut manual.is_all_perfect, "All Perfect");
                        ui.checkbox(&mut manual.is_full_combo, "Full Combo");
                    });
                }
            });
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Live Preview");
            if ui
                .selectable_label(self.presentation_preview_stage == 0, "Intro")
                .clicked()
            {
                self.presentation_preview_stage = 0;
            }
            if ui
                .selectable_label(self.presentation_preview_stage == 1, "Results")
                .clicked()
            {
                self.presentation_preview_stage = 1;
            }
        });

        let level_path =
            (!self.config.level.as_os_str().is_empty()).then(|| self.config.level.clone());
        let cover_path = self
            .config
            .presentation
            .metadata_overrides
            .cover_path
            .clone();
        let jacket_needs_reload = !matches!(
            &self.presentation_preview_jacket,
            Some((cached_cover, cached_level, _))
                if cached_cover == &cover_path && cached_level == &level_path
        );
        if jacket_needs_reload {
            let loaded = crate::chart_presentation::render::load_jacket_bitmap(
                cover_path.as_deref(),
                level_path.as_deref(),
            );
            self.presentation_preview_jacket =
                Some((cover_path.clone(), level_path.clone(), loaded));
        }

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.presentation_preview_stage.hash(&mut hasher);
        cover_path.hash(&mut hasher);
        level_path.hash(&mut hasher);
        if let Ok(json_bytes) = serde_json::to_vec(&self.config.presentation) {
            json_bytes.hash(&mut hasher);
        }
        let preview_key = hasher.finish();

        if preview_key != self.presentation_preview_key || self.presentation_preview_tex.is_none() {
            const PREVIEW_W: u32 = 640;
            const PREVIEW_H: u32 = 360;
            let mut rgb = vec![0u8; (PREVIEW_W * PREVIEW_H * 3) as usize];
            let metadata = crate::chart_presentation::resolve_metadata(
                &self.config.presentation.metadata_overrides,
                None,
            );
            let jacket_ref = self
                .presentation_preview_jacket
                .as_ref()
                .and_then(|(_, _, bmp)| bmp.as_ref());
            if self.presentation_preview_stage == 0 {
                let total_s = self.config.presentation.intro.duration_seconds.max(1.0);
                let local_s = total_s * 0.5;
                crate::chart_presentation::render::render_intro_frame(
                    &mut rgb,
                    PREVIEW_W,
                    PREVIEW_H,
                    &self.config.presentation,
                    &metadata,
                    jacket_ref,
                    local_s,
                    total_s,
                );
            } else {
                let total_s = self.config.presentation.results.duration_seconds.max(1.0);
                let local_s = total_s * 0.5;
                let preview_results = self.config.presentation.manual_results.clone().unwrap_or(
                    ChartResultsSummary {
                        source: ResultDataSource::AutoplayForecast,
                        score: 1_000_000,
                        perfect: 1200,
                        great: 0,
                        good: 0,
                        bad: 0,
                        miss: 0,
                        max_combo: 1200,
                        is_all_perfect: true,
                        is_full_combo: true,
                        potentially_incomplete: false,
                    },
                );
                crate::chart_presentation::render::render_results_frame(
                    &mut rgb,
                    PREVIEW_W,
                    PREVIEW_H,
                    &self.config.presentation,
                    &metadata,
                    &preview_results,
                    jacket_ref,
                    local_s,
                    total_s,
                );
            }
            let image = egui::ColorImage::from_rgb([PREVIEW_W as usize, PREVIEW_H as usize], &rgb);
            if let Some(tex) = &mut self.presentation_preview_tex {
                tex.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.presentation_preview_tex = Some(ui.ctx().load_texture(
                    "presentation-live-preview",
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.presentation_preview_key = preview_key;
        }

        if let Some(tex) = &self.presentation_preview_tex {
            let max_w = ui.available_width().min(640.0).max(160.0);
            let size = egui::vec2(max_w, max_w * 9.0 / 16.0);
            ui.add(egui::Image::new((tex.id(), size)));
        }
    }
}

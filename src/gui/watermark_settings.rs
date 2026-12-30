use super::*;

impl Desktop {
    pub(super) fn watermark_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Renderer watermark");
        ui.small("Renderer by Nexint. Crediting Sono-Renderer is appreciated, but not strictly required (the watermark suffices as credit).");
        ui.label("Choose one watermark mode. The mode replaces the visibility switches; text, size, and layout are kept.");
        // Custom-only is offered so the project attribution can be hidden. It is never
        // the default: a configuration keeps its mode until a choice here is clicked.
        let current = self.config.watermark.mode();
        for choice in crate::watermark::WatermarkMode::GUI_CHOICES {
            let label = match choice {
                crate::watermark::WatermarkMode::Default => "Default Sono-Renderer watermark",
                crate::watermark::WatermarkMode::CustomWithDefault => {
                    "Custom watermark alongside the Sono-Renderer watermark"
                }
                crate::watermark::WatermarkMode::CustomOnly => {
                    "Custom watermark only (hide the Sono-Renderer watermark)"
                }
                _ => "No watermark",
            };
            if ui.radio(current == choice, label).clicked() && current != choice {
                self.config.watermark.set_mode(choice);
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Load watermark profile...").clicked() {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Load watermark profile")
                    .add_filter("JSON profile", &["json"]);
                if let Some(parent) = self.parent.as_deref() {
                    dialog = dialog.set_parent(parent);
                }
                if let Some(path) = dialog.pick_file() {
                    match self.config.set_watermark_profile(&path) {
                        Ok(()) => {
                            self.summary = format!("Loaded watermark profile: {}", path.display());
                            self.error = false;
                        }
                        Err(error) => {
                            self.summary = format!("Watermark profile failed: {error:#}");
                            self.error = true;
                        }
                    }
                }
            }
            ui.label(format!(
                "{} custom image assets",
                self.config.watermark.assets.len()
            ));
        });
        self.watermark_image_section(ui);
        ui.label(crate::watermark::ATTRIBUTION_TEXT);
        ui.label("Fixed attribution location: bottom-left. Text and location cannot be changed.");
        ui.add_enabled_ui(self.config.watermark.enabled, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut self.config.watermark.attribution.font_size, 6.0..=96.0)
                        .text("Attribution size (px at 1080p)"),
                );
                ui.add(
                    egui::Slider::new(&mut self.config.watermark.attribution.opacity, 0.0..=1.0)
                        .text("Opacity"),
                );
            });
            // The moving mark is switched only by the mode choices above, never by a
            // separate checkbox, so these controls cannot create the custom-only state.
            ui.add_enabled_ui(self.config.watermark.moving.enabled, |ui| {
                let moving = &mut self.config.watermark.moving;
                if let crate::watermark::WatermarkContent::Text { text } = &mut moving.content {
                    ui.horizontal(|ui| {
                        ui.label("Moving text");
                        ui.text_edit_singleline(text);
                    });
                } else {
                    ui.label("Moving image: chosen in the Moving image watermark section above.");
                }
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut moving.font_size, 6.0..=256.0).text("Text size"));
                    ui.add(
                        egui::Slider::new(&mut moving.image_height, 1.0..=1024.0)
                            .text("Image height"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut moving.opacity, 0.0..=1.0).text("Opacity"));
                    ui.add(egui::Slider::new(&mut moving.scale, 0.05..=8.0).text("Scale"));
                    ui.add(
                        egui::Slider::new(&mut moving.rotation_degrees, -180.0..=180.0)
                            .text("Rotation"),
                    );
                });
                egui::ComboBox::from_label("Anchor")
                    .selected_text(format!("{:?}", moving.anchor))
                    .show_ui(ui, |ui| {
                        for (anchor, name) in [
                            (crate::watermark::WatermarkAnchor::TopLeft, "Top left"),
                            (crate::watermark::WatermarkAnchor::TopCenter, "Top center"),
                            (crate::watermark::WatermarkAnchor::TopRight, "Top right"),
                            (crate::watermark::WatermarkAnchor::CenterLeft, "Center left"),
                            (crate::watermark::WatermarkAnchor::Center, "Center"),
                            (
                                crate::watermark::WatermarkAnchor::CenterRight,
                                "Center right",
                            ),
                            (crate::watermark::WatermarkAnchor::BottomLeft, "Bottom left"),
                            (
                                crate::watermark::WatermarkAnchor::BottomCenter,
                                "Bottom center",
                            ),
                            (
                                crate::watermark::WatermarkAnchor::BottomRight,
                                "Bottom right",
                            ),
                        ] {
                            ui.selectable_value(&mut moving.anchor, anchor, name);
                        }
                    });
                let motion = match moving.movement {
                    crate::watermark::WatermarkMovement::Static => 0,
                    crate::watermark::WatermarkMovement::Linear { .. } => 1,
                    crate::watermark::WatermarkMovement::Waypoints { .. } => 2,
                    crate::watermark::WatermarkMovement::RandomWaypoints { .. } => 3,
                };
                let mut selected_motion = motion;
                egui::ComboBox::from_label("Movement")
                    .selected_text(["Static", "Linear", "Waypoints", "Random waypoints"][motion])
                    .show_ui(ui, |ui| {
                        for (value, label) in ["Static", "Linear", "Waypoints", "Random waypoints"]
                            .into_iter()
                            .enumerate()
                        {
                            ui.selectable_value(&mut selected_motion, value, label);
                        }
                    });
                if selected_motion != motion {
                    moving.movement = match selected_motion {
                        0 => crate::watermark::WatermarkMovement::Static,
                        1 => crate::watermark::WatermarkMovement::Linear {
                            velocity: [0.08, 0.06],
                            boundary: crate::watermark::LinearBoundary::Bounce,
                        },
                        2 => crate::watermark::WatermarkMovement::Waypoints {
                            points: vec![[0.15, 0.2], [0.85, 0.8]],
                            segment_seconds: 2.0,
                            interpolation: Default::default(),
                            repeat: true,
                        },
                        _ => crate::watermark::WatermarkMovement::RandomWaypoints {
                            segment_seconds: 2.0,
                            interpolation: Default::default(),
                        },
                    };
                }
                if let crate::watermark::WatermarkMovement::Linear { velocity, boundary } =
                    &mut moving.movement
                {
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut velocity[0], -2.0..=2.0).text("X speed"));
                        ui.add(egui::Slider::new(&mut velocity[1], -2.0..=2.0).text("Y speed"));
                        egui::ComboBox::from_label("Boundary")
                            .selected_text(format!("{:?}", boundary))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    boundary,
                                    crate::watermark::LinearBoundary::Bounce,
                                    "Bounce",
                                );
                                ui.selectable_value(
                                    boundary,
                                    crate::watermark::LinearBoundary::Wrap,
                                    "Wrap",
                                );
                                ui.selectable_value(
                                    boundary,
                                    crate::watermark::LinearBoundary::Clamp,
                                    "Clamp",
                                );
                            });
                    });
                }
                if let crate::watermark::WatermarkMovement::RandomWaypoints {
                    segment_seconds,
                    ..
                }
                | crate::watermark::WatermarkMovement::Waypoints {
                    segment_seconds, ..
                } = &mut moving.movement
                {
                    ui.add(
                        egui::Slider::new(segment_seconds, 0.1..=60.0)
                            .text("Movement interval (seconds)"),
                    );
                }
                let mut animate = moving.animation.is_some();
                ui.checkbox(&mut animate, "Animate scale/rotation/opacity");
                if animate && moving.animation.is_none() {
                    moving.animation = Some(Default::default());
                } else if !animate {
                    moving.animation = None;
                }
                if let Some(animation) = &mut moving.animation {
                    ui.add(
                        egui::Slider::new(&mut animation.period_seconds, 0.1..=120.0)
                            .text("Animation period (seconds)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut animation.scale_amplitude, 0.0..=1.0)
                            .text("Scale amplitude"),
                    );
                    ui.add(
                        egui::Slider::new(&mut animation.rotation_amplitude_degrees, 0.0..=180.0)
                            .text("Rotation amplitude"),
                    );
                    ui.add(
                        egui::Slider::new(&mut animation.opacity_amplitude, 0.0..=1.0)
                            .text("Opacity amplitude"),
                    );
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut moving.timing.start_time)
                            .speed(0.1)
                            .range(0.0..=86400.0)
                            .prefix("Start (s) "),
                    );
                    let mut indefinite = moving.timing.duration.is_none();
                    ui.checkbox(&mut indefinite, "Until end");
                    if indefinite {
                        moving.timing.duration = None;
                    } else {
                        let mut duration = moving.timing.duration.unwrap_or(10.0);
                        ui.add(
                            egui::DragValue::new(&mut duration)
                                .speed(0.1)
                                .range(0.1..=86400.0)
                                .prefix("Duration (s) "),
                        );
                        moving.timing.duration = Some(duration);
                    }
                    ui.checkbox(&mut moving.timing.repeat, "Repeat");
                });
                egui::ComboBox::from_label("Layer")
                    .selected_text(format!("{:?}", moving.layer))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut moving.layer,
                            crate::watermark::WatermarkLayer::AfterBackground,
                            "After background",
                        );
                        ui.selectable_value(
                            &mut moving.layer,
                            crate::watermark::WatermarkLayer::BeforeGameplayUi,
                            "Before gameplay UI",
                        );
                        ui.selectable_value(
                            &mut moving.layer,
                            crate::watermark::WatermarkLayer::AfterGameplayUi,
                            "After gameplay UI",
                        );
                        ui.selectable_value(
                            &mut moving.layer,
                            crate::watermark::WatermarkLayer::Topmost,
                            "Topmost",
                        );
                    });
            });
        });
    }
}

impl Desktop {
    /// Picker for the moving image. It stays usable in every mode, because choosing an image never
    /// changes the mode; when the mode hides the image, the section says so and offers the modes
    /// that show it.
    fn watermark_image_section(&mut self, ui: &mut egui::Ui) {
        let loading = self.file_loads.is_pending();
        let image = self
            .config
            .watermark
            .moving_image_asset()
            .map(str::to_owned);
        ui.separator();
        ui.strong("Moving image watermark");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!loading, egui::Button::new("Choose image..."))
                .clicked()
            {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Choose watermark image")
                    .add_filter("PNG image", &["png"]);
                if let Some(parent) = self.parent.as_deref() {
                    dialog = dialog.set_parent(parent);
                }
                if let Some(path) = dialog.pick_file() {
                    self.start_watermark_image_load(path);
                }
            }
            if image.is_some() {
                let size = image
                    .as_deref()
                    .and_then(|asset| self.config.watermark.loaded_assets.get(asset))
                    .map_or_else(
                        || "not loaded".to_owned(),
                        |bitmap| format!("{} x {} px", bitmap.width, bitmap.height),
                    );
                ui.label(format!("Image set ({size})"));
                if ui
                    .add_enabled(!loading, egui::Button::new("Remove image"))
                    .clicked()
                    && self.config.watermark.remove_moving_image().is_some()
                {
                    self.summary =
                        "Removed the moving image; the moving mark draws its text again."
                            .to_owned();
                    self.error = false;
                }
            } else {
                ui.label("No moving image. The moving mark draws its text. PNG, up to 4096 px and 8 MiB.");
            }
        });
        if image.is_some() {
            let hidden_reason = match self.config.watermark.mode() {
                crate::watermark::WatermarkMode::Default => {
                    Some("the Default mode shows only the Sono-Renderer watermark")
                }
                crate::watermark::WatermarkMode::None => {
                    Some("the No watermark mode hides every watermark")
                }
                _ => None,
            };
            match hidden_reason {
                Some(reason) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 160, 40),
                        format!("Hidden: the image is saved, but {reason}."),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !loading,
                                egui::Button::new("Show alongside Sono-Renderer watermark"),
                            )
                            .clicked()
                        {
                            self.config
                                .watermark
                                .set_mode(crate::watermark::WatermarkMode::CustomWithDefault);
                        }
                        if ui
                            .add_enabled(!loading, egui::Button::new("Show custom only"))
                            .clicked()
                        {
                            self.config
                                .watermark
                                .set_mode(crate::watermark::WatermarkMode::CustomOnly);
                        }
                    });
                }
                None => {
                    ui.label("Shown in the current mode.");
                }
            }
        }
    }

    /// Starts reading and validating a chosen PNG on a worker thread; the UI thread applies it later.
    fn start_watermark_image_load(&mut self, path: std::path::PathBuf) {
        let store = crate::store_paths::user_data_root().join("watermark-assets");
        let job_path = path.clone();
        self.file_loads.start(
            "Loading watermark image",
            file_load::FileLoadIntent::WatermarkImage,
            move || file_load::read_watermark_image(&job_path, &store),
        );
        self.summary = format!("Loading watermark image: {}", path.display());
        self.error = false;
    }

    /// Installs a loaded image on the UI thread. Failures are shown in the status line.
    pub(super) fn apply_watermark_image(
        &mut self,
        source: std::path::PathBuf,
        stored: std::path::PathBuf,
        bitmap: crate::render_ui::UiBitmap,
    ) {
        match self.config.watermark.install_moving_image(
            crate::watermark::GUI_MOVING_IMAGE_ASSET,
            stored,
            bitmap,
        ) {
            Ok(()) => {
                let hidden = self.config.watermark.mode();
                let note = match hidden {
                    crate::watermark::WatermarkMode::Default
                    | crate::watermark::WatermarkMode::None => {
                        " It is hidden in the current mode; choose a custom mode to show it."
                    }
                    _ => "",
                };
                self.summary = format!("Moving image set from {}.{note}", source.display());
                self.error = false;
            }
            Err(error) => {
                self.summary = format!("Watermark image was not applied: {error:#}");
                self.error = true;
            }
        }
    }
}

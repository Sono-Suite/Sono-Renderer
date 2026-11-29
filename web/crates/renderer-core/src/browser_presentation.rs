//! Browser-local adaptation of desktop presentation loading. Composition,
//! animation, scoring, image decoding, and Triangle resizing reuse upstream.
use crate::{formats::LevelData, presentation_assets::*, render_ui::*};
use anyhow::{ensure, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    sync::Arc,
};
use zip::ZipArchive;

pub(crate) struct BrowserPresentation {
    pub config: RendererUiConfig,
    pack: PresentationAssetPack,
    archive: Vec<u8>,
    manifest_root: String,
    profile_root: String,
    last_aspect: Option<String>,
    pub duration: f64,
}

fn safe_source(value: &str) -> Result<String> {
    let value = value.replace('\\', "/");
    ensure!(
        !value.is_empty()
            && !value.contains(':')
            && value
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != ".."),
        "unsafe presentation asset path {value:?}"
    );
    Ok(value)
}
fn directory(value: &str) -> String {
    value
        .rsplit_once('/')
        .map_or(String::new(), |(parent, _)| format!("{parent}/"))
}
fn member(archive: &mut ZipArchive<Cursor<&[u8]>>, path: &str) -> Result<Vec<u8>> {
    let file = archive
        .by_name(path)
        .with_context(|| format!("presentation package is missing {path:?}"))?;
    ensure!(
        file.size() <= 16 * 1024 * 1024,
        "presentation file exceeds 16 MiB: {path}"
    );
    let mut bytes = Vec::new();
    file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 16 * 1024 * 1024,
        "presentation file expands beyond its limit"
    );
    Ok(bytes)
}
fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+' | b'%'))
}

impl BrowserPresentation {
    pub fn load(bytes: &[u8], level: &LevelData) -> Result<Self> {
        ensure!(
            bytes.len() <= 128 * 1024 * 1024,
            "presentation ZIP exceeds 128 MiB"
        );
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).context("presentation package must be ZIP")?;
        ensure!(
            archive.len() <= 10_000,
            "too many presentation archive entries"
        );
        let mut manifests = Vec::new();
        let mut profiles = Vec::new();
        let mut paths = BTreeSet::new();
        for index in 0..archive.len() {
            let file = archive.by_index(index)?;
            if file.is_dir() {
                continue;
            }
            let path = safe_source(file.name())?;
            ensure!(
                paths.insert(path.clone()),
                "duplicate presentation archive path"
            );
            if path.rsplit('/').next() == Some("presentation-pack.json") {
                manifests.push(path.clone());
            }
            if path.rsplit('/').next() == Some("ui-profile.json") {
                profiles.push(path);
            }
        }
        ensure!(
            manifests.len() == 1 && profiles.len() <= 1,
            "ZIP requires one presentation-pack.json and at most one ui-profile.json"
        );
        let pack: PresentationAssetPack =
            serde_json::from_slice(&member(&mut archive, &manifests[0])?)?;
        ensure!(
            pack.format == ASSET_PACK_FORMAT && pack.schema_version == ASSET_PACK_SCHEMA_VERSION,
            "unsupported presentation pack format/version"
        );
        ensure!(
            identity(&pack.id)
                && !pack.name.trim().is_empty()
                && pack.assets.len() <= MAX_ASSET_COUNT,
            "invalid presentation pack identity/count"
        );
        let mut ids = BTreeSet::new();
        for entry in &pack.assets {
            ensure!(
                identity(&entry.id) && ids.insert(&entry.id),
                "invalid or duplicate presentation asset ID"
            );
            safe_source(&entry.source.to_string_lossy())?;
            for variant in &entry.variants {
                safe_source(&variant.source.to_string_lossy())?;
            }
        }
        let mut config = if let Some(profile) = profiles.first() {
            serde_json::from_slice::<RendererUiConfig>(&member(&mut archive, profile)?)?
        } else {
            RendererUiConfig::reference_default()
        };
        config.validate()?;
        if let Some(events) = &config.events_file {
            let path = format!(
                "{}{}",
                profiles.first().map_or(String::new(), |p| directory(p)),
                safe_source(&events.to_string_lossy())?
            );
            let events: Vec<UiGameplayEvent> =
                serde_json::from_slice(&member(&mut archive, &path)?)?;
            config.set_browser_data(BTreeMap::new(), events)?;
        }
        config.prepare_scoring_for_level(level);
        Ok(Self {
            config,
            pack,
            archive: bytes.to_vec(),
            manifest_root: directory(&manifests[0]),
            profile_root: profiles.first().map_or(String::new(), |p| directory(p)),
            last_aspect: None,
            duration: 180.0,
        })
    }

    pub fn prepare(&mut self, width: u32, height: u32) -> Result<()> {
        let mut a = width;
        let mut b = height;
        while b != 0 {
            let next = a % b;
            a = b;
            b = next;
        }
        let aspect = format!("{}:{}", width / a, height / a);
        if self.last_aspect.as_deref() == Some(&aspect) {
            return Ok(());
        }
        let mut required = BTreeSet::new();
        collect_ui_element_assets(&self.config.elements, &mut required);
        let mut maximums = BTreeMap::<String, u32>::new();
        for font in self.config.fonts.values() {
            if !font.asset.is_empty() {
                required.insert(font.asset.clone());
            }
            for asset in font.glyph_assets.values() {
                required.insert(asset.clone());
                maximums
                    .entry(asset.clone())
                    .and_modify(|n| *n = (*n).max(font.glyph_max_dimension.unwrap_or(128)))
                    .or_insert(font.glyph_max_dimension.unwrap_or(128));
            }
        }
        let mut archive = ZipArchive::new(Cursor::new(self.archive.as_slice()))?;
        let mut decoded = BTreeMap::<(String, u32), Arc<UiBitmap>>::new();
        let mut loaded = BTreeMap::new();
        let mut retained = 0usize;
        for alias in required {
            let reference = self
                .config
                .assets
                .get(&alias)
                .with_context(|| format!("HUD references missing asset alias {alias:?}"))?
                .to_string_lossy();
            let source = if let Some(reference) = reference.strip_prefix("pack://") {
                let (id, uri_aspect) = reference
                    .split_once('@')
                    .map_or((reference, None), |(id, aspect)| (id, Some(aspect)));
                let entry = self
                    .pack
                    .assets
                    .iter()
                    .find(|entry| entry.id == id)
                    .with_context(|| format!("pack has no asset {id:?}"))?;
                ensure!(matches!(entry.kind, PresentationAssetKind::Image | PresentationAssetKind::Sprite | PresentationAssetKind::Glyph), "HUD asset {id:?} has unsupported kind {:?}; browser presentation currently supports PNG images", entry.kind);
                // Desktop HUD loading passes no implicit aspect selector. Only
                // an authored @aspect URI selects a variant; responsive layout
                // itself is handled by the unchanged desktop compositor.
                let path = entry
                    .variants
                    .iter()
                    .find(|v| {
                        uri_aspect.is_some() && v.selector.aspect_ratio.as_deref() == uri_aspect
                    })
                    .map_or(&entry.source, |v| &v.source);
                format!(
                    "{}{}",
                    self.manifest_root,
                    safe_source(&path.to_string_lossy())?
                )
            } else {
                format!("{}{}", self.profile_root, safe_source(&reference)?)
            };
            let maximum = maximums.get(&alias).copied().unwrap_or(1024);
            let key = (source.clone(), maximum);
            let bitmap = if let Some(bitmap) = decoded.get(&key) {
                bitmap.clone()
            } else {
                let bytes = member(&mut archive, &source)?;
                let reader =
                    image::ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Png);
                let (w, h) = reader
                    .into_dimensions()
                    .context("presentation assets must be PNG")?;
                ensure!(
                    w > 0 && h > 0 && w.max(h) <= 8192 && u64::from(w) * u64::from(h) <= 16_777_216,
                    "presentation image dimensions exceed limit"
                );
                let mut image =
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?
                        .to_rgba8();
                if w.max(h) > maximum {
                    let scale = f64::from(maximum) / f64::from(w.max(h));
                    image = image::imageops::resize(
                        &image,
                        (f64::from(w) * scale).round().max(1.0) as u32,
                        (f64::from(h) * scale).round().max(1.0) as u32,
                        image::imageops::FilterType::Triangle,
                    );
                }
                retained += image.len();
                ensure!(
                    retained <= 128 * 1024 * 1024,
                    "decoded presentation images exceed 128 MiB"
                );
                let bitmap = Arc::new(UiBitmap {
                    width: image.width(),
                    height: image.height(),
                    rgba: Arc::new(image.into_raw()),
                });
                decoded.insert(key, bitmap.clone());
                bitmap
            };
            loaded.insert(alias, bitmap);
        }
        let events = self.config.loaded_events.clone();
        self.config.set_browser_data(loaded, events)?;
        self.last_aspect = Some(aspect);
        Ok(())
    }

    pub fn state(
        &self,
        packet: &crate::FramePacket,
        fps: u32,
        memory: crate::runtime::Memory,
    ) -> Result<UiFrameState> {
        let time = packet.time_seconds;
        Ok(UiFrameState {
            time,
            frame_rate: f64::from(fps),
            delta_time: packet.report.runtime_update[1],
            progress: (time / self.duration).clamp(0.0, 1.0),
            runtime_entities: packet.report.runtime_entity_count,
            active_entities: packet.report.active_entity_count,
            callbacks: packet.report.callbacks.len(),
            draws: packet.display_list.sprites.len(),
            scheduled_events: packet.report.audio_events.len()
                + packet.report.scheduled_effects.len()
                + packet.report.particle_events.len(),
            memory: Some(memory),
            gameplay: self
                .config
                .gameplay_state_at_with_frame_rate(time, f64::from(fps))?,
            scoring_status: self.config.scoring_status().map(str::to_owned),
            scoring_details: self.config.scoring_details(),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_paths_reject_traversal_and_absolute_paths() {
        for path in ["../a.png", "/a.png", "C:\\a.png", "a/./b", "a//b"] {
            assert!(safe_source(path).is_err(), "{path}");
        }
        assert_eq!(safe_source("glyphs/0.png").unwrap(), "glyphs/0.png");
    }
}

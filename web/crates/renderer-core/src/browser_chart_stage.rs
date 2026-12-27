//! Browser chart intro and results stage frames.
//!
//! Renders the shared root `chart_presentation` stages on request. Gameplay
//! composition is unchanged, and a default (disabled) configuration never
//! reaches this code from the gameplay path.
//!
//! Browser limits: the desktop AP ending plays the embedded `ap.mp4` through
//! FFmpeg, which the browser does not have, so the browser always uses the
//! static results composition. Cover jackets are not loaded (`jacket` is
//! `None`), matching the desktop path when no cover file exists.
use crate::{
    chart_presentation::{
        self as cp, ChartPresentationConfig, ChartResultsSummary, ResultDataMode,
    },
    formats::LevelData,
    sono_overlay_scoring::{simulate, ForecastConfig},
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};
use zip::ZipArchive;

const MAX_CHART_MEMBER_BYTES: u64 = 16 * 1024 * 1024;

/// Canonical PNG members used by the shared stage renderer.
const CHART_MEMBER_NAMES: &[&str] = &[
    "assets/start_grad.png",
    "assets/easy_bg.png",
    "assets/normal_bg.png",
    "assets/hard_bg.png",
    "assets/expert_bg.png",
    "assets/master_bg.png",
    "assets/append_bg.png",
    "assets/eternal_bg.png",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartStage {
    Intro,
    Results,
}

impl ChartStage {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "intro" => Ok(Self::Intro),
            "results" => Ok(Self::Results),
            other => bail!("unknown chart presentation stage {other:?}"),
        }
    }
}

/// Copy the chart PNG members from a presentation package, keyed by canonical name.
/// Members absent from the package are skipped; the renderer then draws without them.
pub(crate) fn chart_members_from_package(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).context("presentation package must be ZIP")?;
    let mut found = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().replace('\\', "/");
        let Some(key) = CHART_MEMBER_NAMES
            .iter()
            .find(|key| name == **key || name.ends_with(&format!("/{key}")))
        else {
            continue;
        };
        if found.contains_key(*key) {
            continue;
        }
        ensure!(
            file.size() <= MAX_CHART_MEMBER_BYTES,
            "chart presentation asset exceeds 16 MiB: {name}"
        );
        let mut member = Vec::new();
        file.by_ref()
            .take(MAX_CHART_MEMBER_BYTES + 1)
            .read_to_end(&mut member)?;
        ensure!(
            member.len() as u64 <= MAX_CHART_MEMBER_BYTES,
            "chart presentation asset expands beyond 16 MiB: {name}"
        );
        found.insert((*key).to_string(), member);
    }
    Ok(found)
}

/// Results shown on the ending screen, using the same source rules as the desktop export.
fn results_summary(
    config: &ChartPresentationConfig,
    level: Option<&LevelData>,
) -> Result<ChartResultsSummary> {
    if matches!(config.results_source, ResultDataMode::Manual) {
        if let Some(manual) = config.manual_results.clone() {
            return Ok(manual);
        }
    }
    let level = level.context("load a level before rendering the results stage")?;
    let forecast_config = ForecastConfig {
        level_rating: cp::resolve_metadata(&config.metadata_overrides, level.metadata.as_ref())
            .level
            .and_then(|s| s.parse::<f64>().ok()),
        ..Default::default()
    };
    Ok(match simulate(level, &forecast_config) {
        Ok(forecast) => cp::summary_from_autoplay_forecast(&forecast),
        Err(_) => ChartResultsSummary {
            source: cp::ResultDataSource::AutoplayForecast,
            score: 0,
            perfect: 0,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 0,
            is_all_perfect: false,
            is_full_combo: false,
            potentially_incomplete: true,
        },
    })
}

/// Render one stage frame as RGB24. `base` is the frozen gameplay frame the
/// stage is drawn over (intro: first frame; results: last frame), or black when absent.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stage_rgb(
    config: &ChartPresentationConfig,
    level: Option<&LevelData>,
    stage: ChartStage,
    width: u32,
    height: u32,
    local_seconds: f64,
    total_seconds: f64,
    base: Option<&[u8]>,
) -> Result<Vec<u8>> {
    ensure!(width > 0 && height > 0, "stage frame size must be positive");
    ensure!(
        cp::typography::font_available(),
        "chart presentation font is not loaded; install it with set_chart_font first"
    );
    ensure!(
        local_seconds.is_finite() && total_seconds.is_finite() && total_seconds > 0.0,
        "stage timing must be finite and the stage duration positive"
    );
    let frame_bytes = width as usize * height as usize * 3;
    let mut rgb = match base {
        Some(base) => {
            ensure!(
                base.len() == frame_bytes,
                "base frame must be {frame_bytes} bytes"
            );
            base.to_vec()
        }
        None => vec![0; frame_bytes],
    };
    let metadata = cp::resolve_metadata(
        &config.metadata_overrides,
        level.and_then(|l| l.metadata.as_ref()),
    );
    match stage {
        ChartStage::Intro => cp::render::render_intro_frame(
            &mut rgb,
            width,
            height,
            config,
            &metadata,
            None,
            local_seconds,
            total_seconds,
        ),
        ChartStage::Results => {
            let results = results_summary(config, level)?;
            cp::render::render_results_frame_with_video(
                &mut rgb,
                width,
                height,
                config,
                &metadata,
                &results,
                None,
                local_seconds,
                total_seconds,
                false,
            );
        }
    }
    Ok(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `JSON.stringify(defaultChartPresentationConfig())` from `web/src/lib/renderer/chart-presentation.ts`.
    const TS_DEFAULT_JSON: &str = r#"{"enabled":false,"introEnabled":true,"resultsEnabled":true,"onlyOnFullChart":true,"metadataOverrides":{},"style":{"backgroundColor":[12,14,22,255],"accentColor":[82,196,255,255],"textColor":[245,247,250,255],"fontSize":48,"animationPreset":"fade"},"intro":{"durationSeconds":5,"transitionSeconds":0},"results":{"durationSeconds":6.333333333333333,"transitionSeconds":0},"resultsSource":"auto","aspectMode":"16:9"}"#;

    #[test]
    fn typescript_default_config_parses_to_disabled_defaults() {
        let parsed: ChartPresentationConfig = serde_json::from_str(TS_DEFAULT_JSON).unwrap();
        parsed.validate().unwrap();
        assert!(!parsed.enabled);
        assert!(parsed.intro_enabled && parsed.results_enabled && parsed.only_on_full_chart);
        assert_eq!(parsed.aspect_mode, cp::AspectMode::SixteenNine);
        assert_eq!(parsed.style.font_size, 48.0);
        assert!((parsed.intro.duration_seconds - 5.0).abs() < 1e-12);
        assert_eq!(parsed.results_source, ResultDataMode::Auto);
    }

    #[test]
    fn stage_names_parse_and_reject_unknown() {
        assert_eq!(ChartStage::parse("intro").unwrap(), ChartStage::Intro);
        assert_eq!(ChartStage::parse("results").unwrap(), ChartStage::Results);
        assert!(ChartStage::parse("outro").is_err());
    }

    #[test]
    fn disabled_default_intro_stage_renders_over_black_base_without_panic() {
        let config: ChartPresentationConfig = serde_json::from_str(TS_DEFAULT_JSON).unwrap();
        let mut enabled = config.clone();
        enabled.enabled = true;
        let frame =
            render_stage_rgb(&enabled, None, ChartStage::Intro, 320, 180, 0.5, 5.0, None).unwrap();
        assert_eq!(frame.len(), 320 * 180 * 3);
        assert!(frame.iter().any(|&b| b != 0), "intro stage drew nothing");
    }

    #[test]
    fn stage_rejects_bad_geometry_timing_and_base_length() {
        let config: ChartPresentationConfig = serde_json::from_str(TS_DEFAULT_JSON).unwrap();
        assert!(
            render_stage_rgb(&config, None, ChartStage::Intro, 0, 180, 0.0, 5.0, None).is_err()
        );
        assert!(render_stage_rgb(
            &config,
            None,
            ChartStage::Intro,
            320,
            180,
            f64::NAN,
            5.0,
            None
        )
        .is_err());
        assert!(
            render_stage_rgb(&config, None, ChartStage::Intro, 320, 180, 0.0, 0.0, None).is_err()
        );
        assert!(render_stage_rgb(
            &config,
            None,
            ChartStage::Intro,
            320,
            180,
            0.0,
            5.0,
            Some(&[0u8; 4])
        )
        .is_err());
    }

    #[test]
    fn results_stage_without_level_or_manual_summary_is_an_error() {
        let config: ChartPresentationConfig = serde_json::from_str(TS_DEFAULT_JSON).unwrap();
        assert!(
            render_stage_rgb(&config, None, ChartStage::Results, 320, 180, 0.0, 6.0, None).is_err()
        );
    }

    #[test]
    fn package_without_chart_members_yields_empty_map() {
        let mut bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut bytes));
            writer
                .start_file::<_, ()>("assets/other.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, b"x").unwrap();
            writer.finish().unwrap();
        }
        assert!(chart_members_from_package(&bytes).unwrap().is_empty());
        assert!(chart_members_from_package(b"not a zip").is_err());
    }
}

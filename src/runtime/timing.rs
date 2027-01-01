use super::VmContext;
use crate::watch_numeric::watch_single;
use anyhow::{bail, Result};

/// Validate the required numeric level fields for Sonolus' automatic timing
/// archetypes before import defaults can turn absent fields into zeroes.
pub(crate) fn validate_standard_timing_entity_data(
    archetype: &str,
    data: &serde_json::Value,
    entity_index: usize,
) -> Result<()> {
    let required = match archetype {
        "#BPM_CHANGE" => &["#BEAT", "#BPM"][..],
        "#TIMESCALE_CHANGE" => &["#BEAT", "#TIMESCALE"][..],
        _ => return Ok(()),
    };
    let Some(data) = data.as_array() else {
        // The general level-data importer reports the invalid data shape.
        return Ok(());
    };
    for name in required {
        let value = data
            .iter()
            .find(|entry| entry.get("name").and_then(serde_json::Value::as_str) == Some(name))
            .and_then(|entry| entry.get("value"))
            .and_then(serde_json::Value::as_f64);
        if value.is_none() {
            bail!(
                "level entity {entity_index} ({archetype}) must provide numeric data field {name}"
            );
        }
    }
    Ok(())
}

/// Build the beat-keyed BPM map shared by the native and browser Watch hosts.
pub(crate) fn build_bpm_map(
    changes: impl IntoIterator<Item = (f64, f64, usize)>,
) -> Result<Vec<(f64, f64)>> {
    let mut changes = changes.into_iter().collect::<Vec<_>>();
    for (beat, bpm, entity_id) in &changes {
        if !beat.is_finite() || !bpm.is_finite() || *bpm <= 0.0 {
            bail!("#BPM_CHANGE entity {entity_id} has invalid beat/BPM ({beat}, {bpm})");
        }
    }
    changes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    Ok(changes
        .into_iter()
        .map(|(beat, bpm, _)| (beat, bpm))
        .collect())
}

impl VmContext {
    /// Scaled time from the change active at `time`; with none, `time` itself.
    pub fn scaled_time(&self, time: f64) -> Result<f64> {
        let (anchor_time, anchor_scaled) = self
            .time_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .copied()
            .unwrap_or((0.0, 0.0));
        Ok(anchor_scaled + (time - anchor_time) * self.time_to_timescale(time)?)
    }
    pub fn time_to_timescale(&self, time: f64) -> Result<f64> {
        Ok(self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(_, scale)| *scale)
            .unwrap_or(1.0))
    }
    pub(super) fn time_to_starting_time(&self, time: f64) -> Result<f64> {
        Ok(self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(at, _)| *at)
            .unwrap_or(0.0))
    }
    pub(super) fn time_to_starting_scaled_time(&self, time: f64) -> Result<f64> {
        match self.timescale_map.iter().rev().find(|(at, _)| *at <= time) {
            Some((at, _)) => self.scaled_time(*at),
            None => Ok(0.0),
        }
    }
    /// Build the time-keyed scale and integrated scaled-time maps from the
    /// standard beat-valued level entities. This transformation is shared by
    /// both Watch hosts so their timeline semantics cannot drift.
    pub(crate) fn build_timescale_maps_from_beats(
        &self,
        changes: impl IntoIterator<Item = (f64, f64, usize)>,
    ) -> Result<(Vec<(f64, f64)>, Vec<(f64, f64)>)> {
        let mut converted = Vec::new();
        for (beat, scale, entity_id) in changes {
            if !beat.is_finite() || !scale.is_finite() {
                bail!(
                    "#TIMESCALE_CHANGE entity {entity_id} has invalid beat/timescale ({beat}, {scale})"
                );
            }
            converted.push((
                self.level_beat_to_time(watch_single(beat))?,
                watch_single(scale),
                entity_id,
            ));
        }
        converted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        let timescale_map = converted
            .iter()
            .map(|(time, scale, _)| (*time, *scale))
            .collect::<Vec<_>>();

        // Scaled time starts at the first change's own time and integrates the
        // scale of each change from there.
        let mut points: Vec<(f64, f64)> = Vec::with_capacity(timescale_map.len());
        let mut previous: Option<(f64, f64, f64)> = None;
        for &(time, scale) in &timescale_map {
            let scaled =
                previous.map_or(time, |(at, factor, scaled)| scaled + factor * (time - at));
            previous = Some((time, scale, scaled));
            points.push((time, scaled));
        }
        Ok((points, timescale_map))
    }
    /// (start beat, BPM, start time) of the change active at `beat`, or zeros.
    /// Start times accumulate from 0 at the first change.
    fn bpm_change_at(&self, beat: f64) -> (f64, f64, f64) {
        let mut found = (0.0, 0.0, 0.0);
        let mut previous: Option<(f64, f64, f64)> = None;
        for &(start, bpm) in &self.bpm_map {
            let (start, bpm) = (watch_single(start), watch_single(bpm));
            let time = previous.map_or(0.0, |(before, per_minute, time)| {
                time + watch_single(start - before) * (60.0 / per_minute)
            });
            previous = Some((start, bpm, time));
            if start <= beat {
                found = (start, bpm, time);
            }
        }
        found
    }
    /// With no change at or before `beat` the BPM is zero, so the result is not
    /// finite.
    pub(crate) fn beat_to_time(&self, beat: f64) -> Result<f64> {
        let (start, bpm, time) = self.bpm_change_at(beat);
        Ok(watch_single(beat - start) * 60.0 / bpm + time)
    }
    pub(super) fn beat_to_starting_time(&self, beat: f64) -> Result<f64> {
        Ok(self.bpm_change_at(beat).2)
    }
    /// The time of a level's time-scale change. A change placed before the first
    /// BPM change is extrapolated at the first BPM, so that the host maps stay
    /// finite.
    fn level_beat_to_time(&self, beat: f64) -> Result<f64> {
        let Some(&(first_beat, first_bpm)) = self.bpm_map.first() else {
            bail!("beat conversion requires a configured BPM map");
        };
        if beat < watch_single(first_beat) {
            return Ok(
                watch_single(beat - watch_single(first_beat)) * 60.0 / watch_single(first_bpm)
            );
        }
        self.beat_to_time(beat)
    }
    pub(super) fn beat_to_starting_beat(&self, beat: f64) -> Result<f64> {
        Ok(self.bpm_change_at(beat).0)
    }
    pub(super) fn bpm_at_beat(&self, beat: f64) -> Result<f64> {
        Ok(self.bpm_change_at(beat).1)
    }
}

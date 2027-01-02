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

/// Order `(beat, value, entity)` changes by binary32 beat; of two changes on one
/// beat the one given later comes last, so it takes effect.
fn sort_by_beat(changes: &mut [(f64, f64, usize)]) {
    changes.sort_by(|a, b| {
        watch_single(a.0)
            .total_cmp(&watch_single(b.0))
            .then(a.2.cmp(&b.2))
    });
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
    sort_by_beat(&mut changes);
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
        let mut changes = changes.into_iter().collect::<Vec<_>>();
        sort_by_beat(&mut changes);
        let mut timescale_map = Vec::with_capacity(changes.len());
        for (beat, scale, entity_id) in changes {
            if !beat.is_finite() || !scale.is_finite() {
                bail!(
                    "#TIMESCALE_CHANGE entity {entity_id} has invalid beat/timescale ({beat}, {scale})"
                );
            }
            timescale_map.push((
                self.level_beat_to_time(watch_single(beat))?,
                watch_single(scale),
            ));
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    // Lists and results as in the Testing VM (tests/reference_vm/time_beat.rs).
    #[test]
    fn unsorted_changes_are_ordered_by_beat() {
        let given = |list: &[(f64, f64)]| {
            list.iter()
                .enumerate()
                .map(|(id, &(beat, value))| (beat, value, id))
                .collect::<Vec<_>>()
        };
        let mut context = VmContext {
            bpm_map: build_bpm_map(given(&[
                (0.0, 120.0),
                (8.0, 60.0),
                (4.0, 240.0),
                (4.0, 30.0),
            ]))
            .unwrap(),
            ..VmContext::default()
        };
        let (time_map, timescale_map) = context
            .build_timescale_maps_from_beats(given(&[(0.0, 1.0), (8.0, 2.0), (4.0, 3.0)]))
            .unwrap();
        context.time_map = time_map;
        context.timescale_map = timescale_map;

        assert_eq!(context.bpm_at_beat(5.0).unwrap(), 30.0);
        assert_eq!(context.bpm_at_beat(10.0).unwrap(), 60.0);
        assert_eq!(context.beat_to_time(8.0).unwrap(), 10.0);
        assert_eq!(context.beat_to_starting_time(20.0).unwrap(), 10.0);
        assert_eq!(context.time_to_timescale(3.0).unwrap(), 3.0);
        assert_eq!(context.scaled_time(10.0).unwrap(), 26.0);
        assert_eq!(context.time_to_starting_scaled_time(5.0).unwrap(), 2.0);
    }

    #[test]
    fn beats_equal_in_binary32_keep_the_order_given() {
        let map = build_bpm_map([(4.000_000_01, 60.0, 0), (4.0, 30.0, 1)]).unwrap();
        assert_eq!(map, vec![(4.000_000_01, 60.0), (4.0, 30.0)]);
    }
}

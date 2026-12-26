use super::{VmContext, TEMPORARY_MEMORY_BLOCK, TEMPORARY_MEMORY_SLOTS};
use crate::watch_memory_address::shifted_index;
use anyhow::{bail, Context, Result};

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
    pub fn scaled_time(&self, time: f64) -> Result<f64> {
        let (anchor_time, anchor_scaled) = self
            .time_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .copied()
            .or_else(|| self.time_map.first().copied())
            .context("scaled-time conversion requires a configured time map")?;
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
        let starting_time = self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(at, _)| *at)
            .unwrap_or(0.0);
        self.scaled_time(starting_time)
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
            converted.push((self.beat_to_time(beat)?, scale, entity_id));
        }
        converted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        let timescale_map = converted
            .iter()
            .map(|(time, scale, _)| (*time, *scale))
            .collect::<Vec<_>>();

        // Scaled time is the integral of the active timescale from time zero.
        // Keep zero as an anchor so both positive and negative timestamps have
        // a defined, deterministic value.
        let scale_at_zero = timescale_map
            .iter()
            .rev()
            .find(|(time, _)| *time <= 0.0)
            .map(|(_, scale)| *scale)
            .unwrap_or(1.0);
        let mut points: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        let mut cursor_time = 0.0;
        let mut cursor_scaled = 0.0;
        let mut scale = scale_at_zero;
        for (time, next_scale, _) in converted.iter().filter(|(time, _, _)| *time > 0.0) {
            cursor_scaled += (*time - cursor_time) * scale;
            points.push((*time, cursor_scaled));
            cursor_time = *time;
            scale = *next_scale;
        }
        cursor_time = 0.0;
        cursor_scaled = 0.0;
        for (time, scale_before, _) in converted.iter().rev().filter(|(time, _, _)| *time < 0.0) {
            cursor_scaled -= (cursor_time - *time) * *scale_before;
            points.push((*time, cursor_scaled));
            cursor_time = *time;
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok((points, timescale_map))
    }
    pub(crate) fn beat_to_time(&self, beat: f64) -> Result<f64> {
        if self.bpm_map.is_empty() {
            bail!("beat conversion requires a configured BPM map");
        }
        let mut elapsed = 0.0;
        let mut previous_beat = self.bpm_map[0].0;
        let mut bpm = self.bpm_map[0].1;
        for (next_beat, next_bpm) in self.bpm_map.iter().copied().skip(1) {
            if beat <= next_beat {
                return Ok(elapsed + (beat - previous_beat) * 60.0 / bpm);
            }
            elapsed += (next_beat - previous_beat) * 60.0 / bpm;
            previous_beat = next_beat;
            bpm = next_bpm;
        }
        Ok(elapsed + (beat - previous_beat) * 60.0 / bpm)
    }
    pub(super) fn beat_to_starting_time(&self, beat: f64) -> Result<f64> {
        let starting_beat = self
            .bpm_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= beat)
            .or_else(|| self.bpm_map.first())
            .map(|(at, _)| *at)
            .context("beat conversion requires a configured BPM map")?;
        self.beat_to_time(starting_beat)
    }
    pub(super) fn beat_to_starting_beat(&self, beat: f64) -> Result<f64> {
        self.bpm_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= beat)
            .or_else(|| self.bpm_map.first())
            .map(|(at, _)| *at)
            .context("BPM query requires a configured BPM map")
    }
    pub(super) fn bpm_at_beat(&self, beat: f64) -> Result<f64> {
        self.bpm_map
            .iter()
            .rev()
            .find(|(b, _)| *b <= beat)
            .map(|(_, v)| *v)
            .or_else(|| self.bpm_map.first().map(|(_, v)| *v))
            .context("BPM query requires a configured BPM map")
    }
}

pub(crate) fn temporary_memory_floor(nodes: &[crate::watch::EngineNode]) -> usize {
    fn constant_argument(
        nodes: &[crate::watch::EngineNode],
        node: &crate::watch::EngineNode,
        argument: usize,
    ) -> Option<f64> {
        let child = node.args.get(argument)?.as_u64()? as usize;
        nodes.get(child)?.value.as_ref()?.as_f64()
    }

    fn reserve_range(
        floor: &mut usize,
        block: Option<f64>,
        start: Option<f64>,
        count: Option<f64>,
    ) {
        let Some(block) = block else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        if block != TEMPORARY_MEMORY_BLOCK as f64 {
            return;
        }
        let Some(start) =
            start.filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
        else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        let Some(count) =
            count.filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
        else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        let end = (start as usize)
            .saturating_add(count as usize)
            .min(TEMPORARY_MEMORY_SLOTS);
        *floor = (*floor).max(end);
    }

    let mut floor = 0;
    for node in nodes {
        let Some(name) = node.func.as_deref() else {
            continue;
        };
        match name {
            "Get" | "GetPointed" => {
                if name == "GetPointed" {
                    floor = TEMPORARY_MEMORY_SLOTS;
                } else {
                    reserve_range(
                        &mut floor,
                        constant_argument(nodes, node, 0),
                        constant_argument(nodes, node, 1),
                        Some(1.0),
                    );
                }
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" | "IncrementPost" | "IncrementPre" | "DecrementPost"
            | "DecrementPre" => reserve_range(
                &mut floor,
                constant_argument(nodes, node, 0),
                constant_argument(nodes, node, 1),
                Some(1.0),
            ),
            "GetShifted" => {
                let slot = match (
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                ) {
                    (Some(x), Some(y), Some(stride)) => Some(shifted_index(x, y, stride)),
                    _ => None,
                };
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    slot,
                    Some(1.0),
                );
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                let slot = match (
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                ) {
                    (Some(x), Some(y), Some(stride)) => Some(shifted_index(x, y, stride)),
                    _ => None,
                };
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    slot,
                    Some(1.0),
                );
            }
            "SetPointed"
            | "SetAddPointed"
            | "SetSubtractPointed"
            | "SetMultiplyPointed"
            | "SetDividePointed"
            | "SetModPointed"
            | "SetRemPointed"
            | "SetPowerPointed"
            | "IncrementPostPointed"
            | "IncrementPrePointed"
            | "DecrementPostPointed"
            | "DecrementPrePointed" => {
                floor = TEMPORARY_MEMORY_SLOTS;
            }
            "Copy" => {
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 4),
                );
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                    constant_argument(nodes, node, 4),
                );
            }
            _ => {}
        }
    }
    floor.min(TEMPORARY_MEMORY_SLOTS)
}

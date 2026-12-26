// Adapted from Sono-Renderer src/export_end.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). Native source is read-only.
use crate::{watch::WatchData, watch_runtime::WatchRuntime};
use anyhow::{bail, Context, Result};

pub(crate) fn evidence(runtime: &mut WatchRuntime, watch: &WatchData) -> Result<serde_json::Value> {
    prove_closed_schedule(watch)?;
    let scaled_clock = watch
        .update_spawn
        .and_then(|id| watch.nodes.get(id))
        .is_some_and(|node| {
            node.func.as_deref() == Some("Get")
                && node.args.len() == 2
                && node.args[0]
                    .as_u64()
                    .and_then(|id| watch.nodes.get(id as usize))
                    .and_then(|n| n.value.as_ref())
                    .and_then(|v| v.as_f64())
                    == Some(1001.0)
                && node.args[1]
                    .as_u64()
                    .and_then(|id| watch.nodes.get(id as usize))
                    .and_then(|n| n.value.as_ref())
                    .and_then(|v| v.as_f64())
                    == Some(2.0)
        });
    let (scale, offset) = (if scaled_clock {
        Some((1.0, 0.0))
    } else {
        spawn_timeline(watch)
    })
    .context("Chart end indeterminate: unsupported Watch spawn clock; specify a manual end.")?;
    if !scale.is_finite() || scale <= 0.0 || !offset.is_finite() {
        bail!("Chart end indeterminate: invalid Watch clock; specify a manual end.");
    }
    let report = runtime.export_schedule_evidence()?;
    if scaled_clock
        && runtime
            .context
            .timescale_map
            .iter()
            .any(|(_, scale)| !scale.is_finite() || *scale <= 0.0)
    {
        bail!("Chart end indeterminate: scaled Watch clock is not strictly increasing; specify a manual end.");
    }
    let to_watch = |value: f64| -> Result<f64> {
        let timeline = (value - offset) / scale;
        if !scaled_clock {
            return Ok(timeline);
        }
        let (at, scaled) = runtime
            .context
            .time_map
            .iter()
            .rev()
            .find(|(_, scaled)| *scaled <= timeline)
            .or_else(|| runtime.context.time_map.first())
            .copied()
            .context("Missing scaled clock anchors")?;
        Ok(at + (timeline - scaled) / runtime.context.time_to_timescale(at)?)
    };
    let mut end: f64 = 0.0;
    let mut finite = 0;
    let mut persistent = 0;
    for entity in &runtime.entities {
        let (start, stop) = entity
            .schedule
            .context("Chart end indeterminate: missing schedule")?;
        let input = watch
            .archetypes
            .get(entity.archetype_index)
            .is_some_and(|a| a.has_input);
        if !input && stop >= 1_000_000.0 / 60.0 {
            persistent += 1;
            if start.is_finite() && start < stop {
                end = end.max(to_watch(start)?);
            }
        } else if stop.is_finite() {
            finite += 1;
            if stop > start {
                end = end.max(to_watch(stop)?);
            }
        } else if input {
            bail!("Chart end indeterminate: open-ended input entity; specify a manual end.");
        } else {
            persistent += 1;
        }
    }
    let end = if end > 0.0 {
        (end * 60.0 - 1e-10).ceil() / 60.0 + 1.0 / 60.0
    } else {
        0.0
    };
    Ok(
        serde_json::json!({"scheduleEnd":end,"finiteEntities":finite,"persistentEntities":persistent,"audio": {
        "frame_index":0,"time_seconds":0.0,"events":report.audio_events,"scheduled":report.scheduled_effects,
        "loop_starts":report.scheduled_looped_effects,"loop_stops":report.scheduled_looped_effect_stops
    },"policy":"Native conservative affine-clock/schedule proof; persistent non-input controllers excluded; combine with decoded BGM/SFX and configurable tails."}),
    )
}

// Traverse all branches, including unreachable branches. False negatives are
// acceptable: they produce an explicit indeterminate result, not a guessed end.
fn prove_closed_schedule(watch: &crate::watch::WatchData) -> Result<()> {
    let mut roots = Vec::new();
    roots.extend(watch.update_spawn);
    for a in &watch.archetypes {
        for callback in [
            &a.spawn_time,
            &a.despawn_time,
            &a.initialize,
            &a.update_sequential,
            &a.update_parallel,
            &a.terminate,
        ] {
            if let Some(value) = callback {
                roots.push(value.as_u64().or_else(|| value.get("index").and_then(serde_json::Value::as_u64))
                    .context("whole-chart end is indeterminate: unsupported callback root; use --duration")? as usize);
            }
        }
    }
    let mut visited = std::collections::BTreeSet::new();
    while let Some(index) = roots.pop() {
        if !visited.insert(index) {
            continue;
        }
        let node = watch
            .nodes
            .get(index)
            .context("whole-chart end is indeterminate: invalid graph node")?;
        if matches!(
            node.func.as_deref(),
            Some(
                "Spawn"
                    | "Play"
                    | "PlayScheduled"
                    | "PlayLooped"
                    | "PlayLoopedScheduled"
                    | "StopLooped"
                    | "StopLoopedScheduled"
            )
        ) {
            bail!("whole-chart end is indeterminate: post-preprocess {} at node {} can add entities/audio; use --duration", node.func.as_deref().unwrap(), index);
        }
        for arg in &node.args {
            roots.push(
                arg.as_u64()
                    .context("whole-chart end is indeterminate: unsupported graph argument")?
                    as usize,
            );
        }
    }
    Ok(())
}

/// Small symbolic analysis of a side-effect-free affine spawn clock. It does
/// not execute or skip any playback callbacks. Compiler return wrappers are
/// recognized only when an unconditional Break(1, value) is the first statement.
fn spawn_timeline(watch: &crate::watch::WatchData) -> Option<(f64, f64)> {
    fn literal(w: &crate::watch::WatchData, id: usize) -> Option<f64> {
        w.nodes.get(id)?.value.as_ref()?.as_f64()
    }
    fn args(w: &crate::watch::WatchData, id: usize) -> Option<Vec<usize>> {
        w.nodes
            .get(id)?
            .args
            .iter()
            .map(|v| v.as_u64().map(|i| i as usize))
            .collect()
    }
    fn returned(w: &crate::watch::WatchData, id: usize, depth: usize) -> Option<usize> {
        if depth > 256 {
            return None;
        }
        let node = w.nodes.get(id)?;
        let a = args(w, id)?;
        match node.func.as_deref()? {
            "Break" if a.len() == 2 && literal(w, a[0]) == Some(1.0) => Some(a[1]),
            "Execute" if !a.is_empty() => returned(w, a[0], depth + 1),
            "JumpLoop" if a.len() == 2 && literal(w, a[1]) == Some(0.0) => {
                returned(w, a[0], depth + 1)
            }
            _ => None,
        }
    }
    fn affine(w: &crate::watch::WatchData, id: usize, depth: usize) -> Option<(f64, f64)> {
        if depth > 256 {
            return None;
        }
        if let Some(value) = literal(w, id) {
            return Some((0.0, value));
        }
        let node = w.nodes.get(id)?;
        let a = args(w, id)?;
        match node.func.as_deref()? {
            "Block" if a.len() == 1 => affine(w, returned(w, a[0], depth + 1)?, depth + 1),
            "Get"
                if a.len() == 2
                    && literal(w, a[0]) == Some(1001.0)
                    && literal(w, a[1]) == Some(0.0) =>
            {
                Some((1.0, 0.0))
            }
            "Add" | "Subtract" if !a.is_empty() => {
                let mut out = affine(w, a[0], depth + 1)?;
                for arg in &a[1..] {
                    let value = affine(w, *arg, depth + 1)?;
                    let sign = if node.func.as_deref() == Some("Subtract") {
                        -1.0
                    } else {
                        1.0
                    };
                    out.0 += sign * value.0;
                    out.1 += sign * value.1;
                }
                Some(out)
            }
            "Multiply" if !a.is_empty() => {
                let mut out = (0.0, 1.0);
                for arg in a {
                    let v = affine(w, arg, depth + 1)?;
                    if out.0 != 0.0 && v.0 != 0.0 {
                        return None;
                    }
                    out = (out.0 * v.1 + v.0 * out.1, out.1 * v.1);
                }
                Some(out)
            }
            _ => None,
        }
    }
    watch
        .update_spawn
        .map_or(Some((1.0, 0.0)), |root| affine(watch, root, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn watch(value: serde_json::Value) -> WatchData {
        serde_json::from_value(value).unwrap()
    }
    #[test]
    fn affine_clock_proof_accepts_time_and_rejects_unrecognized_reads() {
        let data = watch(
            serde_json::json!({"updateSpawn":2,"nodes":[{"value":1001},{"value":0},{"func":"Get","args":[0,1]}]}),
        );
        assert_eq!(spawn_timeline(&data), Some((1.0, 0.0)));
        let unknown = watch(
            serde_json::json!({"updateSpawn":2,"nodes":[{"value":1001},{"value":99},{"func":"Get","args":[0,1]}]}),
        );
        assert_eq!(spawn_timeline(&unknown), None);
    }
    #[test]
    fn closed_schedule_proof_rejects_dynamic_entities_and_audio() {
        for operation in ["Spawn", "Play", "PlayScheduled", "PlayLooped"] {
            let data =
                watch(serde_json::json!({"updateSpawn":0,"nodes":[{"func":operation,"args":[]}]}));
            assert!(prove_closed_schedule(&data).is_err());
        }
    }
}

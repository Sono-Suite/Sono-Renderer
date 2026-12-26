use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read};

const MAX_REPLAY_DATA_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
pub(super) const MAX_REPLAY_STREAM_ENTRIES: usize = 1_000_000;

pub(super) fn checked_replay_entry_total(total: usize, additional: usize) -> Result<usize> {
    let total = total
        .checked_add(additional)
        .context("Replay Data stream entry count overflowed")?;
    if total > MAX_REPLAY_STREAM_ENTRIES {
        bail!("Replay Data contains more than {MAX_REPLAY_STREAM_ENTRIES} stream entries");
    }
    Ok(total)
}

/// Replay-provided Watch streams after decoding the official delta encoding.
/// This is optional host input; normal level renders do not require a replay.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WatchReplayStreams {
    pub(super) streams: BTreeMap<i64, Vec<(f64, f64)>>,
}

#[derive(Deserialize)]
struct ReplayDataStream {
    id: i64,
    keys: Vec<f64>,
    values: Vec<f64>,
}

#[derive(Deserialize, Default)]
struct ReplayDataStreamSection {
    #[serde(default)]
    streams: Vec<ReplayDataStream>,
}

impl WatchReplayStreams {
    /// Decode the gzip-compressed JSON Replay Data resource's optional streams.
    /// Expansion is bounded because replay files are external input.
    pub fn from_gzip_json(data: &[u8]) -> Result<Self> {
        if !data.starts_with(&[0x1f, 0x8b]) {
            bail!("Replay Data must be gzip-compressed JSON");
        }
        let mut decoder = flate2::read::GzDecoder::new(data);
        let mut json = Vec::new();
        decoder
            .by_ref()
            .take((MAX_REPLAY_DATA_UNCOMPRESSED_BYTES as u64) + 1)
            .read_to_end(&mut json)
            .context("decompressing Replay Data")?;
        if json.len() > MAX_REPLAY_DATA_UNCOMPRESSED_BYTES {
            bail!(
                "decompressed Replay Data exceeds the {MAX_REPLAY_DATA_UNCOMPRESSED_BYTES}-byte limit"
            );
        }
        let section: ReplayDataStreamSection =
            serde_json::from_slice(&json).context("decoding Replay Data streams")?;

        let mut streams = BTreeMap::new();
        let mut total_entries = 0usize;
        for stream in section.streams {
            if stream.keys.len() != stream.values.len() {
                bail!(
                    "Replay Data stream {} has {} keys and {} values",
                    stream.id,
                    stream.keys.len(),
                    stream.values.len()
                );
            }
            total_entries = checked_replay_entry_total(total_entries, stream.keys.len())?;
            let mut key = 0.0;
            let mut value = 0.0;
            let mut previous_key = None;
            let mut events = Vec::with_capacity(stream.keys.len());
            for (key_delta, value_delta) in stream.keys.into_iter().zip(stream.values) {
                if !key_delta.is_finite() || !value_delta.is_finite() {
                    bail!(
                        "Replay Data stream {} contains a non-finite delta",
                        stream.id
                    );
                }
                key += key_delta;
                value += value_delta;
                if !key.is_finite() || !value.is_finite() {
                    bail!(
                        "Replay Data stream {} delta accumulation overflowed",
                        stream.id
                    );
                }
                if previous_key.is_some_and(|previous| key < previous) {
                    bail!("Replay Data stream {} keys are not ordered", stream.id);
                }
                previous_key = Some(key);
                events.push((key, value));
            }
            if streams.insert(stream.id, events).is_some() {
                bail!("Replay Data contains duplicate stream id {}", stream.id);
            }
        }
        Ok(Self { streams })
    }

    pub(super) fn into_vm_stream_map(self) -> BTreeMap<(i64, i64), Vec<(f64, f64)>> {
        self.streams
            .into_iter()
            .map(|(id, events)| ((id, 0), events))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.streams.len()
    }

    pub fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }
}

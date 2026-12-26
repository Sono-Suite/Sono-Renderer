// Copied presentation pack schema types from Sono-Renderer (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). Browser resolution is in browser_presentation.rs.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};
pub const ASSET_PACK_FORMAT: &str = "sono-renderer-presentation-asset-pack";
pub const ASSET_PACK_SCHEMA_VERSION: u32 = 1;
pub const MAX_ASSET_PACK_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_ASSET_COUNT: usize = 4096;
#[allow(dead_code)]
const MAX_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
#[allow(dead_code)]
const MAX_IMAGE_DIMENSION: u32 = 32768;
#[allow(dead_code)]
const MAX_IMAGE_PIXELS: u64 = 268_435_456;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PresentationAssetKind {
    Image,
    Sprite,
    Glyph,
    Video,
    Audio,
    Font,
    Composition,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AssetVariantSelector {
    /// Human-readable aspect label such as `16:9` or `4:3`.
    pub aspect_ratio: Option<String>,
    pub presentation_preset: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresentationAssetVariant {
    pub source: PathBuf,
    pub selector: AssetVariantSelector,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for PresentationAssetVariant {
    fn default() -> Self {
        Self {
            source: PathBuf::new(),
            selector: AssetVariantSelector::default(),
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresentationAssetEntry {
    /// Stable, pack-local logical identity, independent of GUI element state.
    pub id: String,
    pub source: PathBuf,
    pub kind: PresentationAssetKind,
    pub family: Option<String>,
    pub character: Option<String>,
    pub language: Option<String>,
    pub variant_group: Option<String>,
    pub selector: AssetVariantSelector,
    pub variants: Vec<PresentationAssetVariant>,
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for PresentationAssetEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            source: PathBuf::new(),
            kind: PresentationAssetKind::Image,
            family: None,
            character: None,
            language: None,
            variant_group: None,
            selector: AssetVariantSelector::default(),
            variants: Vec::new(),
            tags: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresentationAssetPack {
    pub format: String,
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub assets: Vec<PresentationAssetEntry>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for PresentationAssetPack {
    fn default() -> Self {
        Self {
            format: ASSET_PACK_FORMAT.into(),
            schema_version: ASSET_PACK_SCHEMA_VERSION,
            id: String::new(),
            name: String::new(),
            description: String::new(),
            assets: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

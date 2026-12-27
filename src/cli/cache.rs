//! Cache-management CLI subcommand and formatting helpers.

use anyhow::Result;
use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum CacheAction {
    /// List managed disk entries and process-local caches.
    List {
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show totals by managed cache category.
    Stats {
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Inspect one store-qualified cache entry (for example appdata:HASH).
    Inspect { id: String },
    /// Validate hashes and metadata for one entry or every managed entry.
    Validate {
        id: Option<String>,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Remove one generated cache entry.
    Remove { id: String },
    /// Clear inactive persistent entries and, unless --disk-only, safe memory caches.
    Clear {
        /// Keep process-local decoded audio, atlas textures, and loaded-program caches.
        #[arg(long)]
        disk_only: bool,
    },
    /// Explicitly prune oldest-use entries until the persistent cache is under this byte limit.
    Prune {
        #[arg(long, value_name = "BYTES")]
        max_bytes: u64,
    },
    /// Recompile a graph from a valid cached graph payload after removing its old entry.
    Rebuild { id: String },
}

pub(crate) fn run_cache_action(action: CacheAction) -> Result<()> {
    use renderer::cache_manager as cache;
    match action {
        CacheAction::List { json } => {
            let inventory = cache::inventory()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&inventory)?);
            } else {
                println!(
                    "Persistent cache entries ({} total, {}):",
                    inventory
                        .regenerable_disk
                        .iter()
                        .map(|cache| cache.entries)
                        .sum::<usize>(),
                    format_cache_bytes(inventory.total_disk_bytes)
                );
                if inventory
                    .regenerable_disk
                    .iter()
                    .all(|cache| cache.entries == 0)
                {
                    println!("  none");
                }
                for entry in &inventory.disk_entries {
                    println!(
                        "  {} | {} | {} | schema {} | {:?} | {}",
                        entry.id,
                        entry.category,
                        format_cache_bytes(entry.size_bytes),
                        entry
                            .schema
                            .map_or_else(|| "unknown".into(), |value| value.to_string()),
                        entry.status,
                        entry.target.as_deref().unwrap_or("target unknown"),
                    );
                    if let Some(created) = entry.created_unix_ms {
                        println!("    created: {}", format_cache_time(created));
                    }
                    if let Some(used) = entry.last_used_unix_ms {
                        println!("    last used: {}", format_cache_time(used));
                    }
                    if let Some(diagnostic) = &entry.diagnostic {
                        println!("    {diagnostic}");
                    }
                }
                for cache in &inventory.regenerable_disk {
                    println!(
                        "  {}: {} entries, {}",
                        cache.category,
                        cache.entries,
                        format_cache_bytes(cache.bytes)
                    );
                }
                println!("Process-local caches:");
                for item in &inventory.memory {
                    println!(
                        "  {}: {} entries, {}{}",
                        item.category,
                        item.entries,
                        item.retained_bytes
                            .map_or_else(|| "size unknown".into(), format_cache_bytes),
                        item.limit_bytes.map_or_else(String::new, |limit| format!(
                            " / {} limit",
                            format_cache_bytes(limit)
                        )),
                    );
                }
                println!("{}", inventory.durable_data_note);
            }
        }
        CacheAction::Stats { json } => {
            let inventory = cache::inventory()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&inventory)?);
            } else {
                println!(
                    "Persistent cache total: {} across {} entries",
                    format_cache_bytes(inventory.total_disk_bytes),
                    inventory
                        .regenerable_disk
                        .iter()
                        .map(|cache| cache.entries)
                        .sum::<usize>()
                );
                let mut categories = std::collections::BTreeMap::<&str, (usize, u64)>::new();
                for entry in &inventory.disk_entries {
                    let value = categories.entry(entry.category).or_default();
                    value.0 += 1;
                    value.1 = value.1.saturating_add(entry.size_bytes);
                }
                for (name, (count, bytes)) in categories {
                    println!("  {name}: {count} entries, {}", format_cache_bytes(bytes));
                }
                for cache in &inventory.regenerable_disk {
                    if cache.category != "Sono-GCC compiled programs" {
                        println!(
                            "  {}: {} entries, {}",
                            cache.category,
                            cache.entries,
                            format_cache_bytes(cache.bytes)
                        );
                    }
                }
                println!("Process-local cache memory:");
                for item in &inventory.memory {
                    println!(
                        "  {}: {} entries, {}{}",
                        item.category,
                        item.entries,
                        item.retained_bytes
                            .map_or_else(|| "size unknown".into(), format_cache_bytes),
                        item.limit_bytes.map_or_else(String::new, |limit| format!(
                            " / {} limit",
                            format_cache_bytes(limit)
                        )),
                    );
                }
                println!("{}", inventory.durable_data_note);
            }
        }
        CacheAction::Inspect { id } => {
            let entry = cache::inspect(&id)?;
            println!("{}", serde_json::to_string_pretty(&entry)?);
        }
        CacheAction::Validate { id, json } => {
            let entries = if let Some(id) = id {
                vec![cache::validate(&id)?]
            } else {
                cache::validate_all()?
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                for entry in &entries {
                    println!(
                        "{}: {:?} — {}",
                        entry.id,
                        entry.status,
                        entry
                            .diagnostic
                            .as_deref()
                            .unwrap_or("integrity checks passed")
                    );
                }
            }
            let invalid = entries
                .iter()
                .filter(|entry| entry.status != renderer::cache_manager::CacheEntryStatus::Valid)
                .count();
            if invalid > 0 {
                anyhow::bail!(
                    "cache validation found {invalid} incompatible or corrupt entr{}",
                    if invalid == 1 { "y" } else { "ies" }
                );
            }
        }
        CacheAction::Remove { id } => {
            let report = cache::remove(&id)?;
            println!(
                "Removed {} cache entry ({}).",
                report.removed_entries,
                format_cache_bytes(report.removed_bytes)
            );
        }
        CacheAction::Clear { disk_only } => {
            let report = cache::clear(!disk_only)?;
            println!(
                "Removed {} persistent entries ({}); skipped {} active entries; cleared {} process-local cache references ({} tempo-analysis entries).",
                report.removed_entries,
                format_cache_bytes(report.removed_bytes),
                report.skipped_active,
                report.cleared_memory_entries,
                report.cleared_tempo_analysis_entries,
            );
        }
        CacheAction::Prune { max_bytes } => {
            let report = cache::prune_to(max_bytes)?;
            println!(
                "Pruned {} entries ({}); skipped {} active entries to meet the requested {} limit.",
                report.removed_entries,
                format_cache_bytes(report.removed_bytes),
                report.skipped_active,
                format_cache_bytes(max_bytes),
            );
        }
        CacheAction::Rebuild { id } => {
            let report = cache::rebuild(&id)?;
            println!(
                "Rebuilt graph {}: {:?} cache, {} regions, {} / {} eligible operations.",
                report.cache_key,
                report.cache_hit,
                report.compiled_regions,
                report.compiled_operations,
                report.eligible_operations,
            );
            if let Some(warning) = report.cache_write_error {
                println!("Persistent cache warning: {warning}");
            }
        }
    }
    Ok(())
}

pub(crate) fn format_cache_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub(crate) fn format_cache_time(unix_ms: u128) -> String {
    let seconds = i64::try_from(unix_ms / 1000).unwrap_or(i64::MAX);
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = second_of_day / 3_600;
    let minute = second_of_day % 3_600 / 60;
    let second = second_of_day % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

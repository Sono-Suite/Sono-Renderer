# Scoring behavior coverage inventory

Audit baseline: `181fe7921b73c192d9e457a493202cbf03257259`. Baseline reference is the tracked `src/sono_overlay_scoring.rs` at that revision; the later clean scoring checkpoint `cbc5b6e6dcb0a57c74f89e929fee6d0075be64ff` retains that implementation. New regression suite: `tests/scoring_regression.rs`; reference outputs in deterministic seeded snapshots were captured against the baseline.

| Feature / invariant | Original implementation path | Existing coverage | New baseline regression coverage | Baseline result / limitation |
|---|---|---|---|---|
| Weight map: normal/critical/flick, slide, trace, head/tail, ticks, holds, damage, fake and zero-weight names | `WEIGHTS`, `known_weight` | Existing extraction and real chart tests | `every_baseline_weight_class_is_locked` enumerates every positive class and known zero names | All listed weights, counts and event presence pass; odd entities outside the table remain uncovered |
| All-flick mappings and base rank count | `note_weight`, `extract_events_with_policy` | `all_flick_mapping_changes_score_weight_but_not_the_rank_count` | `all_flick_substitutions_preserve_base_rank_weight_and_drop_trace_slide_end` | Every substitution pair passes; trace-slide-end output entities remain zero-weight; all-flick score events and rank count distinct |
| Empty/non-array data, missing fields and unknown policy | `extract_events_with_policy` | Existing unknown diagnostics test | `malformed_and_unknown_entities_preserve_exact_error_and_diagnostic_behavior`; `empty_and_non_array_positive_entities_count_weight_without_events` | Empty chart, empty/non-array weighted data, non-string archetype, missing BPM/beat, duplicate numeric-field selection, lexical diagnostics and exact strict first-error text are locked |
| BPM fallback, duplicate changes, order and boundaries | BPM extraction and `resolve_event_times` | Existing BPM conversion test | `bpm_fallback_duplicates_and_strict_timing_boundaries_are_locked`; `unusual_bpm_values_have_baseline_errors_and_timing`; `multiple_negative_bpm_changes_and_pre_first_note_match_baseline`; `positive_first_bpm_anchor_matches_single_and_multiple_change_baseline` | No BPM gives time zero; negative changes, single and multiple positive changes, pre-anchor beats, exact changes, same-beat source order, invalid/nonpositive BPM and overflow are locked |
| Combo thresholds, fractional accumulation, delta truncation, ties-even display | `simulate` combo and score accumulation | Existing progression fixture | `combo_skill_score_deltas_and_state_queries_cover_boundaries`; `rank_thresholds_ties_even_and_fractional_deltas_are_locked` | Combo at 101/201, fractional deltas and 0.5/1.5 ties-to-even display pass |
| Skills, repeated activation, exact expiry and disabled mode | `simulate` skill branch | Existing skill and marker tests | `skills_keep_feedback_overlap_and_disable_rules`; `overlapping_skill_expiry_and_same_time_source_order_are_locked` | Prior judgment persists; exact 5-second expiration, overlap reset and same-time source permutations pass |
| Rating precedence, invalid settings and life clamp | `inferred_rating`, `simulate` | Existing metadata/default test | `rating_precedence_config_errors_and_life_clamp_are_stable`; `metadata_paths_direct_numeric_fallback_and_nonfinite_fallback_are_locked`; `standard_rank_rating_clamps_match_at_both_extremes`; `finite_extreme_configuration_reports_score_overflow_without_panicking` | Direct numeric rating, nested rating.level/value, top-level level/value ignored, default metadata paths; explicit zero; NaN/infinity; low/high clamp and finite score overflow are locked |
| Standard rank thresholds and progress | `rank` | Existing progression tests | `rank_thresholds_ties_even_and_fractional_deltas_are_locked` | At/below/above C, B, A, S and border at rating 5 pass; rating 40 boundary remains uncovered |
| Tournament score and rank thresholds | `rank`, `simulate` | Existing tournament distinction test | `tournament_rank_boundaries_use_base_weight_count`; `tournament_exact_progress_thresholds_use_base_count` | 3-point increments, base-weight rank count, reachable exact thresholds and progress positions pass |
| Simultaneous ordering, intermediate frames, state seek | event sorting, `Forecast::state_at` | Existing direct seek test | `bpm_fallback_duplicates_and_strict_timing_boundaries_are_locked`; `combo_skill_score_deltas_and_state_queries_cover_boundaries` | Same-beat source order, strict query boundary and invalid query are covered |
| Seeded randomized combinations | Combination of extraction, modifier, score and rank paths | None | `deterministic_seeded_sequence_has_locked_intermediate_snapshots` uses seed `0x5eed_cafe_d15c_a11e`, all modes and all-flick settings, fixed score/delta/combo/progress snapshots, and FNV-1a fingerprints of public intermediate frames | Four deterministic 400-note sequences pass on baseline; this is not exhaustive fuzzing |
| Real chart | `simulate`, event extraction and timing | Existing chart unit tests | `real_baumkuchen_fixture_baseline_samples_are_reproducible` loads the checked-in gzip fixture and asserts entity 467 / TransientHiddenTickNote / beat 5.5 and strict adjacent timestamp states; external C05 differential checks all event/frame states for Baumkuchen, DISPLAYHOLIC and bike fixtures | C05 matches the baseline on all compared event and frame fields for these fixtures; coverage is limited to the checked-in charts and selected metrics listed below |
| Renderer consumers, UI and export propagation | `render_ui.rs`, `render.rs`, `video_export.rs`, `gui.rs` | Existing application tests | None | Consumer behavior was not expanded by this scoring-focused suite |

Baseline command: `cargo test --locked --test scoring_regression` — 19 passed, 0 failed on the restored checkpoint before adding the positive-first-anchor vector. That vector was checked directly against the cbc5b6e baseline harness. C05 validation on this checkout: 13/13 scoring module tests and 20/20 scoring regression tests pass; `cargo test --locked --manifest-path web/Cargo.toml -p renderer-core` passes 295 core tests (three optional fixture/presentation cases ignored).

Baumkuchen 2.64 timing note: the baseline computes beat duration as `5.5 * (60.0 / 125.0)`, which rounds to `2.6399999999999997`; the algebraically equivalent `(5.5 * 60.0) / 125.0` rounds to `2.64`. This one-ULP time difference changes strict `state_at(2.64)` selection: querying the event time itself excludes the sixth note, while querying 2.64 includes entity 467. The replacement must match this observable boundary state even though continuous-time comparison uses tolerance. At sampled queries 6.8, 8.8 and 10.64, baseline and replacement select the same discrete frame state.

Source-driven invariants confirmed during test construction: absent BPM changes resolve event times to zero; all-flick trace-slide-end substitutions have zero chosen weight and emit no event; score frames ties-to-even round the cumulative score while deltas truncate differences of unrounded totals; Skill timeline rows preserve prior judgment and update combo-event timestamps; combo multiplier transitions start at combo 101 and repeat every 100; the Baumkuchen chart-time 2.64-second sample expects combo 6 on baseline.

## C05 verification against the preserved checkpoint

The external harness is in the temporary `sono-diff-C05` directory and reads
the baseline scoring source from checkpoint `cbc5b6e`; the Go comparison uses
a temporary copy of `TestingSuite/Sono-Overlay` and does not modify that
checkout.

- Five seeded inputs (1, 42, `0x5eed_cafe_d15c_a11e`, `0xdead_beef`,
  987654321), Standard/Tournament mode, and both flick settings: **20/20**
  sequences match discrete results and continuous values within the harness
  tolerance.
- Real charts: Baumkuchen **755 events / 756 frames**, DISPLAYHOLIC **838 / 839**,
  and bike **752 / 753**. Compared event/frame discrete fields and numeric
  fields showed zero differences. Baumkuchen entity 467 remains at
  `2.6399999999999997`; `state_at(2.64)` selects source 467, combo 6, score
  8762 on both implementations.
- Anchor edges: one BPM at beat 2 / 120 with note beats 1, 2, 3 resolves to
  `[-0.5, 0, 0.5]`; changes at beat 2 / 120 and beat 4 / 60 with note beats
  1 through 5 resolve to `[0, 0, 0.5, 1, 2]`. Negative BPM and same-beat
  duplicate changes also match the baseline.
- Go `CalculateScore` on the copied upstream source produced 756 frames,
  final score 1,074,363, and the Baumkuchen frame at time
  `2.6399999999999997` with score 8,762, agreeing with the Rust baseline and
  C05 chart comparison for those values.
- One local release timing/memory smoke sample ran 5,000 Baumkuchen
  simulations per implementation: baseline 397 μs average per simulation,
  candidate 314 microseconds. Working set after the run was 13,996,032 bytes versus
  14,172,160 bytes; peak working set was 14,000,128 versus 14,176,256 bytes.
  This is a single smoke sample, not a stable performance conclusion or a
  dedicated allocation measurement.
- Independent review found that an intermediate C05 used a reverse linear
  scan in `Forecast::state_at`. With identical varied queries, that version
  measured 9.1× slower on Baumkuchen and 136.7× slower on a 100,000-note
  synthetic chart. The final C05 restores the checkpoint's `partition_point`
  binary search. Repeating the seven-trial harness gives Baumkuchen (756
  frames, 22,271 queries) medians of 400 μs baseline and 414 μs C05; synthetic
  paired duplicate timestamps (100,001 frames, 3,542 queries) gives 850 μs
  baseline and 790 μs C05. Semantic differences are zero, including exact and
  adjacent timestamp queries, duplicate frame times, NaN, and infinities.
  This is one local release run, not a cross-machine performance claim.
- Provenance limits: the differential baseline is the preserved Rust source at
  `cbc5b6e`; the secondary Go run used a temporary copy of the local
  `TestingSuite/Sono-Overlay` source. Neither check is legal clearance or an
  independent review of the upstream adaptation's licensing status. No files
  in that upstream checkout were modified.
- Independent reviews: F marked approved input, normalized parity, and scope
  evidence **PASS**. F marked full access log **UNVERIFIED** and recorded that
  filesystem isolation was not enforced. E approved the final candidate after
  the binary-search correction. The intermediate reverse linear-scan version
  was rejected on performance evidence; it is not the accepted implementation.

# Renderer UI Feature Parity Audit (`src/gui.rs` vs `/renderer`)

> **Status:** Read-only audit complete. No production files were modified.
> **Public Web Route Confirmed:** **`/renderer`** (not `/render`). `web/src/lib/routing/site.ts` maps `/renderer` to `web/src/routes/(site)/_site/renderer/+page.svelte` (1,781 lines), leaving the browser address bar at `/renderer`.
> **Desktop Baseline:** `src/gui.rs` (21,362 lines, `eframe`/`egui`).
> **Browser Baseline:** `web/src/routes/(site)/_site/renderer/+page.svelte` + `web/src/lib/renderer/{client,export-types,export-manager,bundled-assets,audio-effects}.ts`.

## Classification Legend
`Full parity` · `Partial parity` · `Missing (browser-implementable)` · `Native-backend-only` · `Blocked by browser` · `Planned / in progress`

---

## 1. Project & Resource Management
| Feature | Desktop (`src/gui.rs`) | Web (`/renderer`) | Classification |
| --- | --- | --- | --- |
| New / Save / Save As `.sonoproject` | `new_project()`, `save_project()`, `save_project_as()` | None | `Missing (browser-implementable)` |
| Open `.sonoproject` & overrides | `.sonoproject`/`.json` picker; `resolve_config` | None | `Missing (browser-implementable)` |
| Recent projects list | `default_recent_projects_path()` | None (`localStorage` prefs only) | `Missing (browser-implementable)` |
| Drag-and-drop input loading | Supported | `<input type="file">` only | `Missing (browser-implementable)` |
| Bundled NSE/Skin/defaults + update check | Built-in + `nse_updater.rs` | Pre-bundled + SHA-1 verified IndexedDB update | `Full parity` |
| Custom engine ZIP & level selection | File pickers + path fields | `<input type="file">` | `Full parity` |
| Individual resource overrides | `resource_overrides.{particles,effects,background,particle_name}` | Whole SCP/ZIP + `skinName` | `Partial parity` |
| Persistent disk paths & cache manager | `cache_manager_ui()` | Browser sandbox | `Blocked by browser` |
| Presentation ZIP override | `presentation_studio_ui()` | File input + reset | `Partial parity` |

## 2. Sonolus Collection Package (`.scp`) Support
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Loading `.scp` resource archive | Supported | Supported | `Full parity` |
| Selecting skin name inside `.scp` | Supported | Supported | `Full parity` |
| Referencing `.scp` from `.sonoproject` | Supported | None | `Missing (browser-implementable)` |
| Individual overrides from `.scp` | Supported | Whole archive only | `Partial parity` |

## 3. Engine Configuration & Gameplay Settings
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Dynamic engine options + reset + `##LOCALIZE:` | Supported | Supported | `Full parity` |
| Layer toggles (particles / SFX / BGM) | Checkboxes | Volume sliders to 0% | `Partial parity` |
| Gameplay scoring editor (`Sono-Overlay`, `EventTrack`, team power, rating, skills, life) | `gameplay_ui_scoring_editor()` | `hudEnabled`, `animateScore`, `presentationDuration` | `Missing (browser-implementable)` |
| Watch compatibility policy (`Permissive`/`Strict`) | ComboBox | Not exposed | `Missing (browser-implementable)` |
| Full determinism preflight toggle | Checkbox | Not exposed | `Missing (browser-implementable)` |

## 4. Preview Playback, Seeking, Fullscreen, FPS & Audio
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Play / Pause / Restart / ±1 Frame / Seek / Fullscreen / FPS modes / Speed (`1/128×`–`128×`) / BGM & SFX volume / Direct GPU preview | Supported | Supported | `Full parity` |
| Jump to End (`End >\|`) | Supported | Missing | `Missing (browser-implementable)` |
| Preview resolution scaler (`MatchExport`, `1080p`..`360p`) | Supported | Uses export width/height | `Missing (browser-implementable)` |
| Low-latency native `cpal` preview audio | `cpal 0.18.2` | Web Audio API | `Partial parity` |
| Keyboard shortcuts / command palette | Supported | `Enter` on frame input only | `Missing (browser-implementable)` |

## 5. Replay & Autoplay
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Event track / replay scoring source | `UiScoringSource::EventTrack` | Not exposed | `Missing (browser-implementable)` |
| AP autoplay forecast | `UiScoringSource::SonoOverlay` | Presentation animated score only | `Partial parity` |
| Standalone recorded player replay playback | Not standalone | Not present | `Missing (browser-implementable)` |

## 6. MV Configuration
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Local MV file, enable toggle, brightness, follow runtime rotation, speed sync | Supported | Supported | `Full parity` |
| Remote MV URL | `media_acquisition_ui()` | CORS/byte-range URL input | `Partial parity` |
| Aspect / crop control | Not exposed | Not exposed | `Missing (browser-implementable)` |

## 7. Export Profiles, Resolution, FPS & Encoding
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Whole chart / lead-in / tail, speed & audio mode, PCM >512 MiB warning, container/codec | Supported | Supported | `Full parity` |
| Resolution & FPS caps | `2..=8192`, `1..=240` | `1..=4096` (16.7 MP), `1..=240` | `Partial parity` |
| Named saved export profiles | `ConfigProfileManager` | 4 static presets | `Partial parity` |
| Bitrate / CRF / hardware preference | CRF + preset | Bitrate + CRF (SW) + HW pref | `Partial parity` |
| Direct DX12 NVENC / packed GPU RGB / FFmpeg filter threads | Supported | N/A | `Native-backend-only` |
| Stream directly to file | Native path | `showSaveFilePicker` (Chromium-only) | `Partial parity` |

## 8. Render Queue, Cancellation, Overwrite & Progress
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Persistent multi-job queue | `RenderJobManager` | Single active export job | `Missing (browser-implementable)` |
| Cancel + detailed progress reporting | Supported | Supported | `Full parity` |
| Overwrite confirmation modal | `confirm_output_overwrite` | Browser/OS picker handles | `Blocked by browser` |

## 9. History, Telemetry & Diagnostics
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Durable render history & Render Again | Supported | Session `lastExport` only | `Missing (browser-implementable)` |
| Per-frame timing, Watch summary, memory/watchdog diagnostics | Supported | Supported | `Full parity` |
| Performance Lab (`Sono VM` vs `Sono-GCC`) | Supported | N/A | `Native-backend-only` |
| Compatibility report UI | Supported | Not exposed | `Missing (browser-implementable)` |

## 10. Watermark & Attribution
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Enable/disable master switch & fixed bottom-left attribution | Supported | Supported | `Full parity` |
| Font size / opacity / custom profile / moving watermark (`Bounce`/`Wrap`/`Clamp`) | Supported in `src/watermark.rs` | Not exposed (`v1.1.2` planned to share `src/watermark.rs`) | `Missing (browser-implementable)` |

## 11. Faithful HUD & Fast HUD Modes
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Faithful HUD / Fast HUD toggle | Planned for `v1.1.2` | Planned for `v1.1.2` | `Planned / in progress` |
| Presentation HUD enable & animated score | Supported | Supported | `Full parity` |

## 12. VM Execution Modes
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Interpreter (`WatchVm::eval`) & `CompiledWatchGraph` | Supported | Supported | `Full parity` |
| `Sono-GCC` native CDYLIB | Supported | Stub | `Native-backend-only` |
| Browser Watch-to-WASM JIT | N/A | Present, no UI toggle | `Planned / in progress` |
| Experimental Sono-VM (91/91 Priority A ops) | Backend integrated (`62e9451`), GUI toggle pending | Backend integrated (`62e9451`), GUI toggle pending | `Planned / in progress` |

## 13. Error Handling, Notices & Recovery
| Feature | Desktop | Web | Classification |
| --- | --- | --- | --- |
| Inline alerts, Firefox WebGPU notice, WebCodecs/FS API/audio-rate notices, FFmpeg trace | Supported | Supported | `Full parity` |
| One-click "Reload worker" recovery button | N/A | Not present | `Partial parity` |

---

## Route-Scoped UI Revamp Plan (`/renderer` ONLY)
**Hard scope constraint:** Modify **only** `web/src/routes/(site)/_site/renderer/` (and route-local or `web/src/lib/renderer/components/`). Zero changes to homepage, Sonolus browsing routes, `Navbar.svelte`, `+layout.svelte`, or global `app.css`.

1. **Larger preview stage** (`minmax(0, 1fr) 22–26rem` two-column desktop workspace, stacked on mobile/tablet) with `aspect-video` canvas, backend badge, and compact transport bar directly underneath.
2. **Cleaner visual hierarchy** — compact header strip, tabbed/grouped inspector sidebar (*Chart & Engine*, *Audio & MV*, *Export*), sticky *Render Frame / Export / Cancel* action bar with live progress.
3. **Collapsible Advanced & Experimental panels** (closed by default): engine/NSE updater, custom resources, other engine options, encoding internals, performance toggles, telemetry/FFmpeg trace.
4. **Responsive down to 360 px** with `min-h-11` touch targets and zero horizontal overflow.
5. **Scoped keyboard shortcuts** (`Space` play/pause, `ArrowLeft`/`ArrowRight` ±1 frame, `Home`/`End` jump, `F` fullscreen, `Escape` dismiss) ignoring text inputs.
6. **Component split ready for `RendererBackendAdapter`:** `PreviewStage.svelte`, `ChartEnginePanel.svelte`, `AudioMvPanel.svelte`, `ExportPanel.svelte`, `PerformancePanel.svelte`, `StatusBanners.svelte`.

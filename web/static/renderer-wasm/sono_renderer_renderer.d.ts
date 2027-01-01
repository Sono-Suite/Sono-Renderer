/* tslint:disable */
/* eslint-disable */

export class RendererSession {
    free(): void;
    [Symbol.dispose](): void;
    bgm_offset_seconds(): number;
    chart_end_evidence_json(width: number, height: number): string;
    clear_mv_frame(): void;
    composite_presentation(pixels: Uint8Array): Uint8Array;
    disable_mv(): void;
    effect_clip_bindings_json(): string;
    effect_clip_bytes(name: string): Uint8Array;
    engine_configuration_json(): string;
    /**
     * Engine metadata default names per category as a JSON object.
     */
    engine_resource_defaults_json(): string;
    evaluate_frame(frame_index: number, fps: number, width: number, height: number): void;
    evaluate_frame_at_time(frame_index: number, time_seconds: number, width: number, height: number): void;
    frame_audio_events_json(): string;
    frame_scheduled_life_changes_json(): string;
    frame_summary_json(): string;
    gpu_frame_binary_json(): string;
    gpu_frame_json(): string;
    gpu_instance_data_len(): number;
    gpu_instance_data_ptr(): number;
    /**
     * Store a PNG watermark image (1..=4096 px, at most 8 MiB) under `id`; replaces any earlier image with that id.
     */
    insert_watermark_asset(id: string, bytes: Uint8Array): void;
    /**
     * Experimental compiled chart logic. `jit_compile` produces the module for
     * the loaded engine; the host instantiates it and installs each callback.
     */
    jit_compile(): Uint8Array;
    /**
     * `[context address, draw argument offset, evaluation limit]`.
     */
    jit_context(): Uint32Array;
    /**
     * Changes with the engine; code compiled for an earlier one is refused.
     */
    jit_generation(): number;
    jit_install(generation: number, entry: number, table_index: number): boolean;
    /**
     * Return every callback to the interpreter.
     */
    jit_reset(): void;
    load_engine(bytes: Uint8Array): void;
    load_level(bytes: Uint8Array): void;
    /**
     * Keep the bundled Next SEKAI defaults archive, and the bundled Next SEKAI engine (`engine_bytes`)
     * whose default names it uses, for categories chosen as "Next SEKAI default".
     */
    load_next_sekai_defaults(bytes: Uint8Array, engine_bytes: Uint8Array): void;
    load_next_sekai_skin(bytes: Uint8Array): void;
    load_presentation(bytes: Uint8Array): void;
    load_resources(bytes: Uint8Array): void;
    /**
     * Load a custom archive with one choice per category. Each value is "" (engine
     * default), "none" (load nothing; the skin rejects it), or an item name.
     */
    load_resources_with_selection(bytes: Uint8Array, skin: string, background: string, effect: string, particle: string): void;
    load_resources_with_skin_name(bytes: Uint8Array, skin_name: string): void;
    constructor();
    presentation_state_json(): string;
    rasterize_last_frame(): Uint8Array;
    /**
     * Drop a watermark image. Refused while the moving watermark draws it.
     */
    remove_watermark_asset(id: string): void;
    /**
     * Render an intro or results stage frame; `stage` is `intro` or `results`.
     */
    render_chart_stage_rgb(stage: string, width: number, height: number, local_seconds: number, total_seconds: number, base?: Uint8Array | null): Uint8Array;
    render_frame(frame_index: number, fps: number, width: number, height: number): Uint8Array;
    reset(): void;
    /**
     * Keep the frame now held as the place to come back to.
     */
    save_resume_point(): boolean;
    /**
     * Install the Noto Sans JP font used by chart intro/results text (wasm builds only).
     */
    set_chart_font(bytes: Uint8Array): void;
    set_chart_presentation_json(json: string): void;
    set_diagnostics_enabled(enabled: boolean): void;
    set_engine_option_overrides_json(overrides_json: string): void;
    set_mv_follow_runtime_background(enabled: boolean): void;
    set_mv_frame_metadata(width: number, height: number): void;
    set_mv_frame_rgba(width: number, height: number, rgba: Uint8Array, brightness_percent: number): void;
    /**
     * Generate the opt-in jacket background from the four bundled PNG assets and a
     * square PNG or JPEG jacket, then use it as the background image.
     */
    set_pjsekai_background(base: Uint8Array, side_mask: Uint8Array, mask: Uint8Array, frame: Uint8Array, jacket: Uint8Array): void;
    /**
     * Generate the v3 (new UI) jacket background from the seven bundled v3 PNG layers
     * (base, side cover, side mask, centre cover, centre mask, windows, bottom) and a
     * square PNG or JPEG jacket, then use it as the background image.
     */
    set_pjsekai_background_v3(base: Uint8Array, side_cover: Uint8Array, side_mask: Uint8Array, center_cover: Uint8Array, center_mask: Uint8Array, windows: Uint8Array, bottom: Uint8Array, jacket: Uint8Array): void;
    set_presentation_options(enabled: boolean, animate_score: boolean, duration: number): void;
    set_watermark_config_json(json: string): void;
    set_watermark_enabled(enabled: boolean): void;
    /**
     * Select `default`, `custom_with_default`, `custom_only`, or `none`.
     */
    set_watermark_mode(mode: string): void;
    texture_bytes(id: number): Uint8Array;
    texture_info_json(): string;
    /**
     * `WatermarkConfig` JSON for a profile document; validates format and schema. Stateless.
     */
    watermark_config_json_from_profile(bytes: Uint8Array): string;
    /**
     * Profile document (desktop format, schema 1) for a `WatermarkConfig` JSON document. Stateless.
     */
    watermark_profile_json(config_json: string): string;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_renderersession_free: (a: number, b: number) => void;
    readonly renderersession_bgm_offset_seconds: (a: number) => number;
    readonly renderersession_chart_end_evidence_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly renderersession_clear_mv_frame: (a: number) => void;
    readonly renderersession_composite_presentation: (a: number, b: number, c: number) => [number, number, number, number];
    readonly renderersession_disable_mv: (a: number) => void;
    readonly renderersession_effect_clip_bindings_json: (a: number) => [number, number, number, number];
    readonly renderersession_effect_clip_bytes: (a: number, b: number, c: number) => [number, number, number, number];
    readonly renderersession_engine_configuration_json: (a: number) => [number, number, number, number];
    readonly renderersession_engine_resource_defaults_json: (a: number) => [number, number, number, number];
    readonly renderersession_evaluate_frame: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly renderersession_evaluate_frame_at_time: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly renderersession_frame_audio_events_json: (a: number) => [number, number, number, number];
    readonly renderersession_frame_scheduled_life_changes_json: (a: number) => [number, number, number, number];
    readonly renderersession_frame_summary_json: (a: number) => [number, number, number, number];
    readonly renderersession_gpu_frame_binary_json: (a: number) => [number, number, number, number];
    readonly renderersession_gpu_frame_json: (a: number) => [number, number, number, number];
    readonly renderersession_gpu_instance_data_len: (a: number) => number;
    readonly renderersession_gpu_instance_data_ptr: (a: number) => number;
    readonly renderersession_insert_watermark_asset: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly renderersession_jit_compile: (a: number) => [number, number];
    readonly renderersession_jit_context: (a: number) => [number, number];
    readonly renderersession_jit_generation: (a: number) => number;
    readonly renderersession_jit_install: (a: number, b: number, c: number, d: number) => number;
    readonly renderersession_jit_reset: (a: number) => void;
    readonly renderersession_load_engine: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_load_level: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_load_next_sekai_defaults: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly renderersession_load_next_sekai_skin: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_load_presentation: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_load_resources: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_load_resources_with_selection: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number];
    readonly renderersession_load_resources_with_skin_name: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly renderersession_new: () => number;
    readonly renderersession_presentation_state_json: (a: number) => [number, number, number, number];
    readonly renderersession_rasterize_last_frame: (a: number) => [number, number, number, number];
    readonly renderersession_remove_watermark_asset: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_render_chart_stage_rgb: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number, number, number];
    readonly renderersession_render_frame: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly renderersession_reset: (a: number) => void;
    readonly renderersession_save_resume_point: (a: number) => [number, number, number];
    readonly renderersession_set_chart_font: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_set_chart_presentation_json: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_set_diagnostics_enabled: (a: number, b: number) => void;
    readonly renderersession_set_engine_option_overrides_json: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_set_mv_follow_runtime_background: (a: number, b: number) => [number, number];
    readonly renderersession_set_mv_frame_metadata: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_set_mv_frame_rgba: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly renderersession_set_pjsekai_background: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number];
    readonly renderersession_set_pjsekai_background_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => [number, number];
    readonly renderersession_set_presentation_options: (a: number, b: number, c: number, d: number) => [number, number];
    readonly renderersession_set_watermark_config_json: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_set_watermark_enabled: (a: number, b: number) => [number, number];
    readonly renderersession_set_watermark_mode: (a: number, b: number, c: number) => [number, number];
    readonly renderersession_texture_bytes: (a: number, b: number) => [number, number, number, number];
    readonly renderersession_texture_info_json: (a: number) => [number, number, number, number];
    readonly renderersession_watermark_config_json_from_profile: (a: number, b: number, c: number) => [number, number, number, number];
    readonly renderersession_watermark_profile_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly __indirect_function_table: WebAssembly.Table;
    readonly sono_jit_cos: (a: number) => number;
    readonly sono_jit_draw: (a: number, b: number) => number;
    readonly sono_jit_eval: (a: number) => number;
    readonly sono_jit_log: (a: number) => number;
    readonly sono_jit_mem_get: (a: number, b: number) => number;
    readonly sono_jit_mem_get_shifted: (a: number, b: number, c: number, d: number) => number;
    readonly sono_jit_mem_set: (a: number, b: number, c: number) => number;
    readonly sono_jit_mem_set_shifted: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly sono_jit_pow: (a: number, b: number) => number;
    readonly sono_jit_rem: (a: number, b: number) => number;
    readonly sono_jit_sin: (a: number) => number;
    readonly sono_jit_tan: (a: number) => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;

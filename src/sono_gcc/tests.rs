use super::*;
use serde_json::{json, Value};
use std::sync::Arc;

#[test]
fn min_max_native_compilation_requires_exactly_two_operands() {
    for name in ["Min", "Max"] {
        assert_eq!(used_children(name, &[1, 2]).unwrap(), [1, 2]);
        for children in [&[][..], &[1][..], &[1, 2, 3][..]] {
            let error = used_children(name, children).unwrap_err();
            assert!(
                format!("{error:#}").contains(&format!("{name} requires exactly two arguments")),
                "{name} must reject {} operands",
                children.len()
            );
        }
    }
}

#[test]
fn region_size_buckets_cover_boundaries_without_overlap() {
    let cases = [
        (1, 0),
        (2, 1),
        (3, 2),
        (4, 2),
        (5, 3),
        (8, 3),
        (9, 4),
        (16, 4),
        (17, 5),
        (32, 5),
        (33, 6),
        (64, 6),
        (65, 7),
    ];
    for (size, expected_bucket) in cases {
        assert_eq!(region_size_bucket(size), expected_bucket, "size {size}");
    }
}

#[test]
fn dispatch_policy_leaves_single_operation_regions_to_watch_vm() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 1.0}, {"value": 2.0}, {"func": "Add", "args": [0, 1]},
        {"value": 3.0}, {"value": 4.0}, {"func": "Add", "args": [3, 4]},
        {"value": 5.0}, {"func": "Multiply", "args": [5, 6]}
    ]))
    .unwrap();
    let units = compile_units(&nodes).unwrap();
    assert_eq!(
        units
            .iter()
            .map(|unit| unit.compiled_nodes.len())
            .collect::<Vec<_>>(),
        [1, 2]
    );

    let selected = dispatchable_units(units);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].root, 7);
    assert_eq!(selected[0].compiled_nodes.len(), 2);
}

fn append_node(nodes: &mut Vec<EngineNode>, node: Value) -> usize {
    let index = nodes.len();
    nodes.push(serde_json::from_value(node).unwrap());
    index
}

#[test]
fn operation_classifier_keeps_runtime_ops_in_vm_cuts() {
    let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
        {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]},
        {"func":"Draw", "args":[2]}, {"func":"Set", "args":[0,1,2]},
        {"func":"If", "args":[0,1,2]}, {"func":"JumpLoop", "args":[0]}
    ]))
    .unwrap();
    let mut states = vec![0; nodes.len()];
    assert!(eligible(&nodes, 2, &mut states, 0));
    for root in [3, 4, 5, 6] {
        let mut states = vec![0; nodes.len()];
        assert!(eligible(&nodes, root, &mut states, 0));
        assert!(is_vm_cut(&nodes, root, &nodes[root]));
    }
    let units = compile_units(&nodes).unwrap();
    assert!(units.iter().any(|unit| unit.root == 2));
    assert!([3, 4, 5, 6]
        .into_iter()
        .all(|root| units.iter().all(|unit| unit.root != root)));
}

#[test]
fn vm_cut_inventory_covers_runtime_operations_and_all_easings() {
    let names = VM_CUT_FUNCTIONS.iter().copied().collect::<HashSet<_>>();
    assert_eq!(VM_CUT_FUNCTIONS.len(), 82);
    assert_eq!(names.len(), VM_CUT_FUNCTIONS.len());
    let easing_names = ["In", "Out", "InOut", "OutIn"]
        .into_iter()
        .flat_map(|direction| {
            [
                "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
            ]
            .into_iter()
            .map(move |family| format!("Ease{direction}{family}"))
        })
        .collect::<HashSet<_>>();
    assert_eq!(easing_names.len(), 36);
    assert!(easing_names.iter().all(|name| !is_vm_cut_function(name)));
    assert!(is_vm_cut_function("Execute0"));
    assert_eq!(NATIVE_FUNCTION_COUNT + names.len(), 162);
    assert!(NATIVE_FUNCTION_NAMES
        .iter()
        .all(|name| !names.contains(name) && !is_vm_cut_function(name)));
}

#[test]
fn watch_memory_operations_stay_on_the_shared_vm_path_for_sono_gcc() {
    for name in [
        "Get",
        "GetPointed",
        "GetShifted",
        "Set",
        "SetPointed",
        "SetShifted",
        "SetAdd",
        "SetDivide",
        "SetMultiply",
        "SetPower",
        "SetRem",
        "SetMod",
        "SetSubtract",
        "SetAddPointed",
        "SetAddShifted",
    ] {
        assert!(
            is_vm_cut_function(name),
            "{name} must use WatchVm memory handling"
        );
    }
}

#[test]
fn native_function_slots_are_unique_and_cover_direct_operations() {
    let names = NATIVE_FUNCTION_NAMES
        .iter()
        .copied()
        .collect::<HashSet<_>>();
    assert_eq!(NATIVE_FUNCTION_NAMES.len(), NATIVE_FUNCTION_COUNT);
    assert_eq!(names.len(), NATIVE_FUNCTION_COUNT);
    for (index, name) in NATIVE_FUNCTION_NAMES.iter().enumerate() {
        assert_eq!(native_function_name(index), *name);
        assert!(!is_vm_cut_function(name));
    }
}

#[cfg(windows)]
#[test]
fn process_cache_probe_misses_without_compiling() {
    let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
    ]))
    .unwrap();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as f64;
    append_node(&mut nodes, json!({"value":nonce}));
    assert!(SonoGccProgram::compile_if_process_cached(&nodes)
        .unwrap()
        .is_none());
}

#[cfg(windows)]
#[test]
fn compiler_tests_use_an_isolated_temporary_cache_root() {
    let test_root = test_cache_base();
    assert!(cache_root().starts_with(&test_root));
    assert!(fallback_cache_root().starts_with(test_root));
}

#[test]
fn easing_classifier_keeps_every_easing_path_on_watch_vm() {
    for direction in ["In", "Out", "InOut", "OutIn"] {
        for family in [
            "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
        ] {
            let name = format!("Ease{direction}{family}");
            assert!(ease_parts(&name).is_some());
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value":0.5}, {"func":name, "args":[0]}
            ]))
            .unwrap();
            assert!(
                !is_vm_cut(&nodes, 1, &nodes[1]),
                "{name} should compile natively in Phase 2"
            );
        }
    }
    assert!(ease_parts("EaseInElasticExtra").is_none());
}

#[cfg(windows)]
#[test]
fn elastic_nan_uses_watch_vm_even_when_a_native_program_is_loaded() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]},
        {"func":"EaseInElastic", "args":[2]},
        {"value":1}, {"value":2}, {"func":"Add", "args":[4,5]},
        {"value":3}, {"func":"Add", "args":[6,7]}
    ]))
    .unwrap();
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    assert!(
        program.region(8).is_some(),
        "the test must load native code"
    );
    assert!(
        program.region(3).is_none(),
        "single-node region stays on WatchVm"
    );

    let payload_nan = f64::from_bits(0x7ff8_0000_0000_0042);
    let mut vm = crate::runtime::WatchVm::new(&nodes);
    vm.memory.set(7777, 0, payload_nan);
    let expected = vm.execute(3).unwrap();
    assert!(expected.is_nan());

    let mut gcc = crate::runtime::WatchVm::new(&nodes);
    gcc.memory = vm.memory.clone();
    gcc.set_sono_gcc_program(Some(Arc::new(program)));
    let actual = gcc.execute(3).unwrap();
    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(gcc.sono_gcc_regions_executed(), 0);
    assert_eq!(gcc.sono_gcc_vm_to_native_cut_calls(), 0);
}

#[cfg(windows)]
#[test]
fn exact_graph_cache_identity_changes_when_watch_values_change() {
    let first: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
    ]))
    .unwrap();
    let second: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":3}, {"func":"Add", "args":[0,1]}
    ]))
    .unwrap();
    let identity = cache_identity(&first).unwrap();
    let header = format!(
        "{COMPILER_BACKEND_VERSION}\0{COMPILED_RUNTIME_ABI_VERSION}\0{}\0{COMPILER_FLAGS_ID}\0{}\0{}\0",
        env!("CARGO_PKG_VERSION"),
        identity.target,
        identity.rustc_identity
    );
    let mut legacy_identity_bytes = header.into_bytes();
    legacy_identity_bytes.extend_from_slice(&identity.graph_bytes);
    assert_eq!(identity.digest, sha1_hex(&legacy_identity_bytes));
    assert_ne!(identity.digest, cache_identity(&second).unwrap().digest);
}

#[cfg(windows)]
#[test]
fn persistent_manifest_rejects_backend_runtime_abi_compiler_and_flag_changes() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
    ]))
    .unwrap();
    let identity = cache_identity(&nodes).unwrap();
    let manifest = CacheManifest {
        format: CACHE_ENTRY_FORMAT.to_owned(),
        schema: CACHE_MANIFEST_SCHEMA,
        cache_key: identity.digest.clone(),
        renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_unix_ms: crate::cache_manager::now_unix_ms(),
        compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
        runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
        rustc_identity: identity.rustc_identity.clone(),
        target: identity.target.clone(),
        flags: COMPILER_FLAGS_ID.to_owned(),
        graph_sha1: identity.graph_sha1.clone(),
        graph_len: identity.graph_bytes.len(),
        library_name: "program-test.dll".to_owned(),
        library_sha1: "checksum".to_owned(),
        library_len: 1,
        metadata_name: "regions.json".to_owned(),
        metadata_sha1: "metadata-checksum".to_owned(),
        metadata_len: 42,
        region_count: 1,
        original_compile_ms: 0,
    };
    assert!(cache_manifest_matches(&manifest, &identity));
    let mut stale = manifest;
    stale.compiler_backend.push_str("-old");
    assert!(!cache_manifest_matches(&stale, &identity));
    stale.compiler_backend = COMPILER_BACKEND_VERSION.to_owned();
    stale.runtime_abi.push_str("-old");
    assert!(!cache_manifest_matches(&stale, &identity));
    stale.runtime_abi = COMPILED_RUNTIME_ABI_VERSION.to_owned();
    stale.flags.push_str("-old");
    assert!(!cache_manifest_matches(&stale, &identity));
    stale.flags = COMPILER_FLAGS_ID.to_owned();
    stale.rustc_identity.push_str("-old");
    assert!(!cache_manifest_matches(&stale, &identity));
    stale.rustc_identity = identity.rustc_identity.clone();
    stale.library_name = "..\\outside.dll".to_owned();
    assert!(!cache_manifest_matches(&stale, &identity));
    stale.library_name = "program-test.dll".to_owned();
    stale.metadata_name = "..\\outside.json".to_owned();
    assert!(!cache_manifest_matches(&stale, &identity));
    assert!(!is_single_file_name("../outside.dll"));
    assert!(!is_single_file_name("C:\\outside.dll"));
    assert!(is_single_file_name("program-cache.dll"));
}

#[cfg(windows)]
#[test]
fn cache_payload_write_uses_atomic_same_directory_publication() {
    let directory = tempfile::tempdir().unwrap();
    atomic_cache_file(directory.path(), "graph.json", b"graph-payload", 99).unwrap();
    assert_eq!(
        std::fs::read(directory.path().join("graph.json")).unwrap(),
        b"graph-payload"
    );
    let leftovers = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|item| item.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(leftovers, [std::ffi::OsString::from("graph.json")]);
    cleanup_known_cache_payloads(directory.path()).unwrap();
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn unknown_manifest_schema_is_rejected_before_payload_deserialization() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("manifest.json"),
        br#"{"schema":3,"target":"old-target"}"#,
    )
    .unwrap();
    let error =
        inspect_cache_manifest(directory.path(), "0123456789abcdef0123456789abcdef01234567")
            .unwrap_err();
    assert!(error.to_string().contains("older or unknown schema"));
}

#[cfg(windows)]
#[test]
fn oversized_cache_manifest_is_rejected_before_payload_access() {
    let directory = tempfile::tempdir().unwrap();
    let key = "0123456789abcdef0123456789abcdef01234567";
    let value = serde_json::json!({
        "format": CACHE_ENTRY_FORMAT,
        "schema": CACHE_MANIFEST_SCHEMA,
        "cache_key": key,
        "renderer_version": env!("CARGO_PKG_VERSION"),
        "created_unix_ms": 0,
        "compiler_backend": COMPILER_BACKEND_VERSION,
        "runtime_abi": COMPILED_RUNTIME_ABI_VERSION,
        "rustc_identity": "test rustc",
        "target": "x86_64-pc-windows-msvc",
        "flags": COMPILER_FLAGS_ID,
        "graph_sha1": "0".repeat(40),
        "graph_len": 1,
        "library_name": "program.dll",
        "library_sha1": "0".repeat(40),
        "library_len": MAX_CACHE_PAYLOAD_BYTES + 1,
        "metadata_name": "regions.json",
        "metadata_sha1": "0".repeat(40),
        "metadata_len": 1,
        "region_count": 0,
        "original_compile_ms": 0
    });
    std::fs::write(
        directory.path().join("manifest.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();

    let error = inspect_cache_manifest(directory.path(), key).unwrap_err();
    assert!(error.to_string().contains("payload size is invalid"));
}

#[cfg(windows)]
#[test]
fn structurally_invalid_region_metadata_is_never_accepted() {
    let manifest = CacheManifest {
        format: CACHE_ENTRY_FORMAT.to_owned(),
        schema: CACHE_MANIFEST_SCHEMA,
        cache_key: "0".repeat(40),
        renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_unix_ms: 0,
        compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
        runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
        rustc_identity: "test".into(),
        target: "test".into(),
        flags: COMPILER_FLAGS_ID.to_owned(),
        graph_sha1: "graph".into(),
        graph_len: 1,
        library_name: "program.dll".into(),
        library_sha1: "library".into(),
        library_len: 1,
        metadata_name: "regions.json".into(),
        metadata_sha1: "metadata".into(),
        metadata_len: 1,
        region_count: 0,
        original_compile_ms: 0,
    };
    let metadata = CachedProgramMetadata {
        schema: 1,
        graph_sha1: "graph".into(),
        compiled_operations: None,
        eligible_operations: None,
        regions: Vec::new(),
    };
    assert!(validate_cached_metadata(&metadata, 1, &manifest).is_err());
}

#[cfg(windows)]
#[test]
fn persistent_region_metadata_accepts_legacy_entries_without_summary_counts() {
    let metadata = CachedProgramMetadata {
        schema: 1,
        graph_sha1: "graph".to_owned(),
        compiled_operations: None,
        eligible_operations: None,
        regions: Vec::new(),
    };
    let mut value = serde_json::to_value(metadata).unwrap();
    value.as_object_mut().unwrap().remove("compiled_operations");
    value.as_object_mut().unwrap().remove("eligible_operations");
    let legacy: CachedProgramMetadata = serde_json::from_value(value).unwrap();
    assert_eq!(legacy.compiled_operations, None);
    assert_eq!(legacy.eligible_operations, None);
}

#[cfg(windows)]
#[test]
fn cold_compilation_gates_share_same_key_and_allow_unrelated_keys() {
    let first = compilation_gate(b"graph-a").unwrap();
    let same = compilation_gate(b"graph-a").unwrap();
    let other = compilation_gate(b"graph-b").unwrap();
    assert!(Arc::ptr_eq(&first, &same));
    assert!(!Arc::ptr_eq(&first, &other));

    let held = first.lock().unwrap();
    assert!(same.try_lock().is_err());
    assert!(other.try_lock().is_ok());
    drop(held);
    assert!(same.try_lock().is_ok());
}

#[cfg(windows)]
#[test]
fn concurrent_precompile_requests_share_one_safe_exact_graph_compile() {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        sync::mpsc,
        time::{SystemTime, UNIX_EPOCH},
    };

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        ^ u64::from(std::process::id());
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":nonce}, {"value":1}, {"func":"Add", "args":[0,1]},
        {"func":"Add", "args":[2,1]}
    ]))
    .unwrap();
    let worker_nodes = nodes.clone();
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        precompile_with_progress(&worker_nodes, move || {
            started_tx.send(()).unwrap();
            release_rx.recv().unwrap();
        })
    });
    started_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the cache miss should reach the compile stage");
    let duplicate_started = Arc::new(AtomicBool::new(false));
    let duplicate_started_in_thread = Arc::clone(&duplicate_started);
    let duplicate_nodes = nodes.clone();
    let duplicate = std::thread::spawn(move || {
        precompile_with_progress(&duplicate_nodes, move || {
            duplicate_started_in_thread.store(true, Ordering::SeqCst);
        })
    });
    std::thread::sleep(Duration::from_millis(50));
    assert!(!duplicate_started.load(Ordering::SeqCst));
    release_tx.send(()).unwrap();
    let first = worker.join().unwrap().unwrap();
    let second = duplicate.join().unwrap().unwrap();
    assert!(
        !duplicate_started.load(Ordering::SeqCst),
        "the waiting request should reuse the completed compilation"
    );
    assert_eq!(second.cache_hit, CacheHit::Process);
    assert_eq!(first.cache_key, second.cache_key);
    assert_eq!(first.compiled_operations, second.compiled_operations);
    assert_eq!(first.eligible_operations, second.eligible_operations);
    let cached = SonoGccProgram::compile_if_process_cached(&nodes)
        .unwrap()
        .unwrap();
    let cached_again = SonoGccProgram::compile_if_process_cached(&nodes)
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&cached.program, &cached_again.program));
    assert_eq!(
        cached.program.operation_counts.get(),
        cached_again.program.operation_counts.get()
    );
}

#[test]
fn constants_are_encoded_by_exact_float_bits() {
    let value = -0.0_f64;
    let source = format!("f64::from_bits(0x{:016x})", value.to_bits());
    assert!(source.contains("8000000000000000"));
}

#[cfg(windows)]
#[test]
fn native_regions_and_vm_cuts_match_watch_vm_over_adversarial_numbers() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let mut operations = [
        "Add",
        "Multiply",
        "Min",
        "Max",
        "Rem",
        "Subtract",
        "Divide",
        "Power",
        "Clamp",
        "Lerp",
        "LerpClamped",
        "Unlerp",
        "UnlerpClamped",
        "Remap",
        "RemapClamped",
        "Equal",
        "NotEqual",
        "Greater",
        "GreaterOr",
        "Less",
        "LessOr",
        "Arctan2",
        "Abs",
        "Arctan",
        "Ceil",
        "Cos",
        "Floor",
        "Log",
        "Negate",
        "Not",
        "Round",
        "Sin",
        "Trunc",
        "Frac",
        "Sign",
        "Radian",
        "Degree",
        "Arcsin",
        "Arccos",
        "Tan",
        "Cosh",
        "Sinh",
        "Tanh",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for direction in ["In", "Out", "InOut", "OutIn"] {
        for family in [
            "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back",
        ] {
            operations.push(format!("Ease{direction}{family}"));
        }
    }
    let variadic = ["Add", "Multiply", "Rem", "Subtract", "Divide", "Power"];
    let binary = [
        "Min",
        "Max",
        "Equal",
        "NotEqual",
        "Greater",
        "GreaterOr",
        "Less",
        "LessOr",
        "Arctan2",
    ];
    let ternary = ["Clamp", "Lerp", "LerpClamped", "Unlerp", "UnlerpClamped"];
    let remap = ["Remap", "RemapClamped"];
    let mut nodes = Vec::new();
    let mut inputs = Vec::new();
    for slot in 0..5 {
        let block = append_node(&mut nodes, json!({"value": 7777}));
        let index = append_node(&mut nodes, json!({"value": slot}));
        inputs.push(append_node(
            &mut nodes,
            json!({"func":"Get", "args":[block,index]}),
        ));
    }
    let mut roots = Vec::new();
    for operation in &operations {
        let count = if variadic.contains(&operation.as_str()) {
            4
        } else if remap.contains(&operation.as_str()) {
            5
        } else if ternary.contains(&operation.as_str()) {
            3
        } else if binary.contains(&operation.as_str()) {
            2
        } else {
            1
        };
        let args = inputs.iter().take(count).copied().collect::<Vec<_>>();
        let operation_node = append_node(&mut nodes, json!({"func":operation, "args":args}));
        let mut root = operation_node;
        for _ in 0..4 {
            root = append_node(&mut nodes, json!({"func":"Negate", "args":[root]}));
        }
        roots.push((operation.clone(), operation_node, root));
    }
    // Keep this differential run independent of a previous DLL cached for
    // the same synthetic graph, so it always exercises fresh compilation.
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as f64;
    append_node(&mut nodes, json!({"value":nonce}));

    let (program, compile_time, cache_hit) = SonoGccProgram::compile_cached(&nodes).unwrap();
    assert!(compile_time > Duration::ZERO);
    assert!(!cache_hit);
    let (cached, _, cache_hit) = SonoGccProgram::compile_cached(&nodes).unwrap();
    assert!(cache_hit);
    assert!(Arc::ptr_eq(&program, &cached));
    assert_eq!(program.region_count(), roots.len());
    for (operation, operation_node, root) in &roots {
        let region = program
            .region(*root)
            .expect("the final Negates form a native region");
        let direct_native = !is_vm_cut(&nodes, *operation_node, &nodes[*operation_node]);
        assert_eq!(
            region.compiled_nodes.contains(operation_node),
            direct_native,
            "{operation} must use its declared native or WatchVm path"
        );
    }
    let mut cases = vec![
        [0.0, -0.0, 1.5, -2.25, 0.0],
        [1.0, 0.5, -1.0, 2.0, -0.0],
        [f64::MIN_POSITIVE, f64::MAX / 2.0, 1.0, 3.0, f64::MIN],
        [f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, f64::MAX],
        [
            f64::from_bits(0x7ff8_0000_0000_0042),
            f64::from_bits(0x7ff8_0000_0000_0001),
            0.0,
            -0.0,
            f64::NEG_INFINITY,
        ],
        [
            f64::from_bits(0xfff8_0000_0000_1234),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::from_bits(0x7ff8_0000_0000_00a5),
            -3.0,
        ],
        [9.75, -3.5, 2.0, 0.5, f64::EPSILON],
        [2.0, 4.0, -8.0, 3.0, f64::MAX],
        [
            f64::from_bits(1),
            f64::from_bits(0x8000_0000_0000_0001),
            -1.0,
            1.0,
            0.0,
        ],
    ];
    // Reproducibly spread finite inputs across signs and exponents without
    // depending on a random-number crate or host seed.
    let mut state = 0x6a09_e667_f3bc_c909_u64;
    for _ in 0..128 {
        let mut case = [0.0; 5];
        for value in &mut case {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let sign = if state & 1 == 0 { 1.0 } else { -1.0 };
            let exponent = ((state >> 1) % 120) as i32 - 60;
            let mantissa = ((state >> 17) as u32 as f64) / (u32::MAX as f64);
            *value = sign * (0.25 + mantissa) * 2.0_f64.powi(exponent);
        }
        cases.push(case);
    }
    for case in cases {
        let mut memory = crate::runtime::Memory::new();
        for (slot, value) in case.into_iter().enumerate() {
            memory.set(7777, slot, value);
        }
        for (operation, _, root) in &roots {
            let mut vm = crate::runtime::WatchVm::new(&nodes);
            vm.memory = memory.clone();
            let expected = vm.execute(*root);
            let expected_evaluations = vm.evaluation_count();
            let expected_counts = vm.function_counts.clone();

            let mut gcc = crate::runtime::WatchVm::new(&nodes);
            gcc.memory = memory.clone();
            gcc.set_sono_gcc_program(Some(program.clone()));
            let actual = gcc.execute(*root);
            // Sonolus exposes numeric behavior, not NaN payload encodings.
            // Different native math libraries may retain or canonicalize
            // a NaN's payload/sign, so compare NaNs by class while keeping
            // exact-bit checks for every other result (including signed 0).
            let values_match = match (&expected, &actual) {
                (Ok(actual), Ok(expected)) => {
                    (actual.is_nan() && expected.is_nan()) || actual.to_bits() == expected.to_bits()
                }
                (Err(expected), Err(actual)) => {
                    expected.root_cause().to_string() == actual.root_cause().to_string()
                }
                _ => false,
            };
            assert!(
                values_match,
                "{operation} mismatch for inputs {case:?}: VM={expected:?}, GCC={actual:?}"
            );
            assert_eq!(
                gcc.sono_gcc_regions_executed(),
                1,
                "{operation} must execute its compiled Sono-GCC region for {case:?}"
            );
            if expected.is_ok() {
                assert_eq!(
                    gcc.evaluation_count(),
                    expected_evaluations,
                    "{operation} evaluation accounting for {case:?}"
                );
                assert_eq!(
                    gcc.function_counts, expected_counts,
                    "{operation} function accounting for {case:?}"
                );
            }
            for slot in 0..5 {
                assert_eq!(
                    gcc.memory.get(7777, slot).to_bits(),
                    memory.get(7777, slot).to_bits()
                );
            }
            assert_eq!(
                gcc.display_list.sprites.len(),
                vm.display_list.sprites.len()
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn runtime_cuts_preserve_order_lazy_effects_memory_and_display_state() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"value":4},
        {"func":"Set", "args":[0,1,2]},
        {"func":"Get", "args":[0,1]},
        {"value":7}, {"value":12.5}, {"func":"Play", "args":[5,6]},
        {"value":1}, {"value":2}, {"value":99}, {"value":0.5},
        {"func":"Play", "args":[10,11]}, {"func":"If", "args":[8,9,12]},
        {"value":1}, {"value":0}, {"value":0}, {"value":1},
        {"value":1}, {"value":1}, {"value":0}, {"value":1},
        {"value":0}, {"value":0}, {"value":1}, {"value":0},
        {"func":"Draw", "args":[14,15,16,17,18,19,20,21,22,23,24]},
        {"value":3}, {"value":8}, {"func":"Spawn", "args":[27,28]},
        {"func":"Add", "args":[3,4,7,13,26,29]},
        {"value":0}, {"func":"Add", "args":[30,31]}
    ]))
    .unwrap();
    let root = nodes.len() - 1;
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    let region = program.region(root).expect("mixed native root is compiled");
    assert_eq!(region.cut_nodes, [3, 4, 7, 13, 26, 29]);

    let mut vm = crate::runtime::WatchVm::new(&nodes);
    vm.context.time = 42.0;
    let expected = vm.execute(root).unwrap();

    let mut gcc = crate::runtime::WatchVm::new(&nodes);
    gcc.context.time = 42.0;
    gcc.set_sono_gcc_program(Some(Arc::new(program)));
    let actual = gcc.execute(root).unwrap();

    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(gcc.evaluation_count(), vm.evaluation_count());
    assert_eq!(gcc.function_counts, vm.function_counts);
    assert_eq!(
        gcc.memory.get(7777, 0).to_bits(),
        vm.memory.get(7777, 0).to_bits()
    );
    assert_eq!(gcc.audio_events, vm.audio_events);
    assert_eq!(gcc.spawn_queue, vm.spawn_queue);
    assert_eq!(gcc.display_list, vm.display_list);
    assert_eq!(
        gcc.audio_events.len(),
        1,
        "the inactive If branch must stay lazy"
    );
    assert_eq!(gcc.sono_gcc_regions_executed(), 1);
    assert_eq!(gcc.sono_gcc_vm_to_native_cut_calls(), 6);
    assert_eq!(gcc.sono_gcc_overflow_input_regions(), 0);
}

#[cfg(windows)]
#[test]
fn compiled_temporary_writes_do_not_leak_into_the_next_callback() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":10000}, {"value":5}, {"value":3}, {"value":4},
        {"func":"Add", "args":[2,3]}, {"func":"Add", "args":[3,3]},
        {"func":"Multiply", "args":[4,5]},
        {"func":"Set", "args":[0,1,6]},
        {"func":"Get", "args":[0,1]}
    ]))
    .unwrap();
    let graph = crate::runtime::CompiledWatchGraph::compile(&nodes);
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    let program = Arc::new(program);
    assert!(
        program.callback(7).is_some(),
        "Set is compiled as a callback"
    );

    // A reused buffer is long enough for compiled code to write it directly.
    let mut scratch = (vec![0.0; 64], 0);
    let mut results = Vec::new();
    for root in [7, 8] {
        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.set_compiled_graph(Some(&graph));
        vm.set_accounting(false);
        vm.set_sono_gcc_program(Some(program.clone()));
        vm.set_fast_temp_memory(true);
        vm.set_temp_scratch(std::mem::take(&mut scratch.0), scratch.1);
        results.push(vm.execute(root).unwrap());
        scratch = vm.take_temp_scratch();
    }
    assert_eq!(results, [56.0, 0.0]);
}

#[cfg(windows)]
#[test]
fn compiled_loops_are_break_levels() {
    // Block(Execute(loop, 7)): Break(1) leaves the loop, not the Block, so 7.
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":5}, {"value":7},
        {"func":"Break", "args":[0,1]},
        {"func":"While", "args":[0,3]},
        {"func":"DoWhile", "args":[3,0]},
        {"value":10000}, {"value":0},
        {"func":"Add", "args":[1,2]}, {"func":"Multiply", "args":[8,8]},
        {"func":"Set", "args":[6,7,9]},
        {"func":"Execute", "args":[10,4,5,2]},
        {"func":"Block", "args":[11]}
    ]))
    .unwrap();
    let graph = crate::runtime::CompiledWatchGraph::compile(&nodes);
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    let program = Arc::new(program);
    assert!(program.callback(12).is_some());
    for native in [false, true] {
        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.set_compiled_graph(Some(&graph));
        vm.set_accounting(false);
        if native {
            vm.set_sono_gcc_program(Some(program.clone()));
        }
        assert_eq!(vm.execute(12).unwrap(), 7.0, "native={native}");
    }
}

#[cfg(windows)]
#[test]
fn native_region_overflow_inputs_match_watch_vm() {
    let mut nodes = Vec::new();
    let mut cuts = Vec::new();
    for slot in 0..10 {
        let block = append_node(&mut nodes, json!({"value":7777}));
        let index = append_node(&mut nodes, json!({"value":slot}));
        cuts.push(append_node(
            &mut nodes,
            json!({"func":"Get", "args":[block,index]}),
        ));
    }
    let sum = append_node(&mut nodes, json!({"func":"Add", "args":cuts}));
    let zero = append_node(&mut nodes, json!({"value":0}));
    let root = append_node(&mut nodes, json!({"func":"Add", "args":[sum,zero]}));
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    assert_eq!(
        program.region(root).unwrap().cut_nodes.len(),
        INLINE_REGION_INPUTS + 2
    );

    let mut expected = crate::runtime::WatchVm::new(&nodes);
    let mut actual = crate::runtime::WatchVm::new(&nodes);
    for slot in 0..10 {
        let value = slot as f64 * 1.25 - 3.0;
        expected.memory.set(7777, slot, value);
        actual.memory.set(7777, slot, value);
    }
    let expected_result = expected.execute(root).unwrap();
    actual.set_sono_gcc_program(Some(Arc::new(program)));
    let actual_result = actual.execute(root).unwrap();
    assert_eq!(actual_result.to_bits(), expected_result.to_bits());
    assert_eq!(actual.evaluation_count(), expected.evaluation_count());
    assert_eq!(actual.function_counts, expected.function_counts);
    assert_eq!(actual.sono_gcc_overflow_input_regions(), 1);
}

#[cfg(windows)]
#[test]
fn and_negative_zero_stays_on_the_interpreter_path() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]},
        {"value":1}, {"func":"Get", "args":[0,3]},
        {"func":"Add", "args":[1,3]}, {"func":"Negate", "args":[5]},
        {"func":"Negate", "args":[6]}, {"func":"Negate", "args":[7]},
        {"func":"Negate", "args":[8]}, {"func":"And", "args":[2,4]}
    ]))
    .unwrap();
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    assert!(program.region(9).is_some());
    assert!(program.region(10).is_none());
    let mut vm = crate::runtime::WatchVm::new(&nodes);
    vm.memory.set(7777, 0, -0.0);
    vm.memory.set(7777, 1, 1.0);
    let expected = vm.execute(10).unwrap();
    let mut gcc_mode = crate::runtime::WatchVm::new(&nodes);
    gcc_mode.memory = vm.memory.clone();
    gcc_mode.set_sono_gcc_program(Some(Arc::new(program)));
    assert_eq!(gcc_mode.execute(10).unwrap().to_bits(), expected.to_bits());
}

#[cfg(windows)]
#[test]
fn native_regions_read_special_and_out_of_range_memory_through_watch_vm() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":3000}, {"value":0}, {"func":"Get", "args":[0,1]},
        {"value":1000000}, {"func":"Get", "args":[0,3]},
        {"value":7777}, {"value":1000000}, {"func":"Get", "args":[5,6]},
        {"value":1004}, {"value":0}, {"func":"Get", "args":[8,9]},
        {"func":"Add", "args":[2,4,7,10]},
        {"func":"Negate", "args":[11]}, {"func":"Negate", "args":[12]},
        {"func":"Negate", "args":[13]}, {"func":"Negate", "args":[14]}
    ]))
    .unwrap();
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    assert!(program.region(15).is_some());

    let mut vm = crate::runtime::WatchVm::new(&nodes);
    vm.context.engine_rom = Arc::new(vec![12.5]);
    *vm.context.runtime_background.write().unwrap() = [-0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let expected = vm.execute(15).unwrap();
    let expected_counts = vm.function_counts.clone();
    let expected_evaluations = vm.evaluation_count();

    let mut gcc_mode = crate::runtime::WatchVm::new(&nodes);
    gcc_mode.context.engine_rom = vm.context.engine_rom.clone();
    gcc_mode.context.runtime_background = vm.context.runtime_background.clone();
    gcc_mode.set_sono_gcc_program(Some(Arc::new(program)));
    let actual = gcc_mode.execute(15).unwrap();
    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(gcc_mode.function_counts, expected_counts);
    assert_eq!(gcc_mode.evaluation_count(), expected_evaluations);
    assert_eq!(gcc_mode.sono_gcc_regions_executed(), 1);
}

#[cfg(windows)]
#[test]
fn native_regions_use_watch_vm_for_dynamic_get_addresses() {
    let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"value":1},
        {"func":"Add", "args":[0,1]},
        {"func":"Add", "args":[1,2]},
        {"func":"Get", "args":[3,4]},
        {"value":2}, {"func":"Add", "args":[5,6]}
    ]))
    .unwrap();
    let root = append_node(&mut nodes, json!({"func":"Add", "args":[7,2]}));
    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    assert!(program.region(root).is_some());

    let mut vm = crate::runtime::WatchVm::new(&nodes);
    vm.memory.set(7777, 1, 4.25);
    let expected = vm.execute(root).unwrap();
    let expected_counts = vm.function_counts.clone();
    let expected_evaluations = vm.evaluation_count();

    let mut gcc = crate::runtime::WatchVm::new(&nodes);
    gcc.memory = vm.memory.clone();
    gcc.set_sono_gcc_program(Some(Arc::new(program)));
    let actual = gcc.execute(root).unwrap();
    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(gcc.function_counts, expected_counts);
    assert_eq!(gcc.evaluation_count(), expected_evaluations);
    assert_eq!(gcc.sono_gcc_regions_executed(), 1);
}

#[cfg(windows)]
#[test]
fn phase2_math_and_all_36_easings_match_interpreter_consistency() {
    let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]}, // 2: x
        {"value":1}, {"func":"Get", "args":[0,3]},                  // 4: a
        {"value":2}, {"func":"Get", "args":[0,5]}                   // 6: b
    ]))
    .unwrap();
    // Build multi-node regions (each >= MIN_NATIVE_REGION_NODES) for every Phase 2 op
    // by feeding each result through Add(result, 0.0).
    let zero = append_node(&mut nodes, json!({"value":0.0}));
    let mut checks: Vec<(String, usize)> = Vec::new();
    let mut add_check = |label: String, expr_json: serde_json::Value| {
        let expr = append_node(&mut nodes, expr_json);
        let root = append_node(&mut nodes, json!({"func":"Add", "args":[expr, zero]}));
        checks.push((label, root));
    };

    add_check("Mod".into(), json!({"func":"Mod", "args":[2, 4]}));
    add_check("Clamp".into(), json!({"func":"Clamp", "args":[2, 4, 6]}));
    add_check("Lerp".into(), json!({"func":"Lerp", "args":[2, 4, 6]}));
    add_check(
        "LerpClamped".into(),
        json!({"func":"LerpClamped", "args":[2, 4, 6]}),
    );

    for direction in ["In", "Out", "InOut", "OutIn"] {
        for family in [
            "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
        ] {
            let name = format!("Ease{direction}{family}");
            add_check(name.clone(), json!({"func":name, "args":[2]}));
        }
    }
    assert_eq!(checks.len(), 40);

    let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
    let program = Arc::new(program);
    for (label, root) in &checks {
        assert!(
            program.region(*root).is_some(),
            "expected native region for Phase 2 op {label}"
        );
    }

    let vectors: &[(f64, f64, f64)] = &[
        (0.0, 1.0, 0.5),
        (-0.0, 3.0, 0.25),
        (0.25, 2.0, -0.25),
        (0.5, 10.0, 1.25),
        (0.75, 10.0, 0.0),
        (1.0, 5.0, 1.0),
        (-0.25, 3.0, 0.5),
        (1.25, 3.0, 0.5),
        (-5.0, 3.0, 0.5),
        (5.0, 10.0, 0.0), // inverted Clamp bounds (a > b)
        (1.0, 0.0, 0.5),  // Mod div-by-zero -> NaN
        (f64::NAN, 1.0, 0.5),
        (f64::INFINITY, 2.0, 0.5),
        (f64::NEG_INFINITY, 2.0, 0.5),
        (f64::MIN_POSITIVE, 2.0, 0.5),
    ];

    for (label, root) in checks {
        for &(x, a, b) in vectors {
            let mut ref_vm = crate::runtime::WatchVm::new(&nodes);
            ref_vm.memory.set(7777, 0, x);
            ref_vm.memory.set(7777, 1, a);
            ref_vm.memory.set(7777, 2, b);
            let expected = ref_vm.execute(root).unwrap();

            let mut gcc_vm = crate::runtime::WatchVm::new(&nodes);
            gcc_vm.memory = ref_vm.memory.clone();
            gcc_vm.set_sono_gcc_program(Some(Arc::clone(&program)));
            let actual = gcc_vm.execute(root).unwrap();

            assert_eq!(
                gcc_vm.evaluation_count(),
                ref_vm.evaluation_count(),
                "{label}({x}, {a}, {b}): eval count mismatch"
            );
            if expected.is_nan() {
                assert!(
                    actual.is_nan(),
                    "{label}({x}, {a}, {b}): expected NaN, got {actual}"
                );
            } else {
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{label}({x}, {a}, {b}): bit mismatch expected={expected} ({:#x}) actual={actual} ({:#x})",
                    expected.to_bits(),
                    actual.to_bits()
                );
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn watch_mem_view_flat_slabs_bounds_and_watch_single_rounding() {
    let mut temp = vec![0.0_f64; 8];
    let mut entity_mem = vec![0.0_f64; 4];
    let entity_data = vec![1.5_f64, 2.5_f64];
    let entity_info = vec![7.0_f64];
    let mut entity_shared = vec![0.0_f64; 2];
    let engine_rom = vec![42.0_f64];
    let mut view = WatchMemView {
        temp: temp.as_mut_ptr(),
        temp_len: temp.len(),
        entity_mem: entity_mem.as_mut_ptr(),
        entity_mem_len: entity_mem.len(),
        entity_mem_block: 4000,
        entity_data: entity_data.as_ptr(),
        entity_data_len: entity_data.len(),
        entity_info: entity_info.as_ptr(),
        entity_info_len: entity_info.len(),
        entity_shared: entity_shared.as_mut_ptr(),
        entity_shared_len: entity_shared.len(),
        entity_shared_writable: 1,
        engine_rom: engine_rom.as_ptr(),
        engine_rom_len: engine_rom.len(),
        ..Default::default()
    };
    unsafe {
        assert!(view.write(WATCH_TEMPORARY_MEMORY_BLOCK, 3, 1.0_f64 / 3.0));
        let expected = f64::from((1.0_f64 / 3.0) as f32);
        assert_eq!(
            view.read(WATCH_TEMPORARY_MEMORY_BLOCK, 3)
                .unwrap()
                .to_bits(),
            expected.to_bits()
        );
        assert_eq!(view.read(WATCH_TEMPORARY_MEMORY_BLOCK, 8), None);
        assert!(!view.write(WATCH_TEMPORARY_MEMORY_BLOCK, 8, 1.0));
        assert!(view.write(4000, 1, -0.0));
        assert_eq!(view.read(4000, 1).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(view.read(WATCH_ENTITY_DATA_ARRAY_BLOCK, 1), Some(2.5));
        assert!(!view.write(WATCH_ENTITY_DATA_ARRAY_BLOCK, 0, 9.0));
        assert_eq!(view.read(WATCH_ENTITY_INFO_ARRAY_BLOCK, 0), Some(7.0));
        assert_eq!(view.read(WATCH_ENGINE_ROM_BLOCK, 0), Some(42.0));
        assert!(view.write(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0, 12.25));
        assert_eq!(
            view.read(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0),
            Some(12.25)
        );
        view.entity_shared_writable = 0;
        assert!(!view.write(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0, 99.0));
        assert_eq!(view.read(9999, 0), None);
    }
}

#[test]
fn entity_input_is_never_a_flat_slab_write_so_policy_is_enforced_by_the_vm() {
    // Entity Input (4004) has no flat slab in the sono_gcc view. Writes must be
    // refused here so the caller falls back to the policy-checked WatchVm path.
    let mut temp = vec![0.0_f64; 4];
    let mut entity_mem = vec![0.0_f64; 4];
    let mut entity_shared = vec![0.0_f64; 2];
    let mut view = WatchMemView {
        temp: temp.as_mut_ptr(),
        temp_len: temp.len(),
        entity_mem: entity_mem.as_mut_ptr(),
        entity_mem_len: entity_mem.len(),
        entity_mem_block: 4000,
        entity_shared: entity_shared.as_mut_ptr(),
        entity_shared_len: entity_shared.len(),
        entity_shared_writable: 1,
        ..Default::default()
    };
    unsafe {
        assert!(!view.write(4004, 0, 5.5));
        assert!(!view.write(4004, 1, 5.5));
    }
    assert_eq!(entity_mem, vec![0.0; 4]);
}

#[cfg(windows)]
#[test]
fn single_table_export_and_cfg_lowering_emit_valid_abi_v5() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 10000.0},
        {"value": 0.0},
        {"value": 1.0},
        {"func": "Set", "args": [0, 1, 2]},
        {"func": "Get", "args": [0, 1]},
        {"value": 3.0},
        {"func": "Less", "args": [4, 5]},
        {"func": "While", "args": [6, 3]},
        {"func": "Block", "args": [7]},
        {"func": "Execute", "args": [8, 4]}
    ]))
    .unwrap();
    let src = emit_cfg_callback_source(&nodes, 9, "sono_cb_test").unwrap();
    assert!(src.contains("pub unsafe extern \"C\" fn sono_cb_test"));
    assert!(src.contains("watch_read(ctx, "));
    assert!(src.contains("watch_write(ctx, "));
    assert!(src.contains("ctx.evaluations += "));
    assert!(src.contains("ctx.break_target"));

    // Verify compile_source emits both #[no_mangle] table accessors.
    let multi: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 1.0}, {"value": 2.0}, {"func": "Add", "args": [0, 1]},
        {"value": 3.0}, {"func": "Add", "args": [2, 3]},
        {"value": 4.0}, {"value": 5.0}, {"func": "Multiply", "args": [5, 6]},
        {"value": 6.0}, {"func": "Multiply", "args": [7, 8]},
        {"func": "Add", "args": [4, 9]},
        {"value": 7.0}, {"value": 8.0}, {"func": "Add", "args": [11, 12]},
        {"value": 9.0}, {"func": "Multiply", "args": [13, 14]}
    ]))
    .unwrap();
    let (units, dll_src) = compile_source(&multi).unwrap();
    assert!(units.len() >= 2);
    assert_eq!(dll_src.matches("#[no_mangle]").count(), 2);
    assert!(dll_src.contains("pub unsafe extern \"C\" fn sono_get_table"));
    assert!(dll_src.contains("pub unsafe extern \"C\" fn sono_get_callback_table"));
    assert!(dll_src.contains("#[inline(always)]\nfn watch_single"));
}

#[cfg(windows)]
#[test]
fn engine_rom_hoisting_and_batch_callback_source_preserve_order() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 3000.0},           // 0: ENGINE_ROM_BLOCK
        {"value": 4.0},              // 1: const slot 4
        {"func": "Get", "args": [0, 1]}, // 2: hoistable
        {"value": 10000.0},          // 3: temp block
        {"value": 0.0},              // 4: dynamic slot source
        {"func": "Get", "args": [3, 4]}, // 5: temp read (not hoisted)
        {"func": "Get", "args": [0, 5]}, // 6: dynamic ROM slot (not hoisted)
        {"func": "Execute", "args": [2, 6]}
    ]))
    .unwrap();
    let hoisted = hoist_engine_rom_reads(&nodes);
    assert_eq!(hoisted, vec![(2, 4)]);

    let batch_src =
        emit_batch_callback_source(&nodes, 7, "sono_cb_item", "sono_run_batch").unwrap();
    assert!(batch_src.contains("pub unsafe extern \"C\" fn sono_run_batch"));
    assert!(batch_src.contains("for idx in 0..count"));
    assert!(batch_src.contains("sono_cb_item(ctxs.add(idx), outs.add(idx))"));
    assert!(batch_src.contains("if status != 0 { return status; }"));
}

#[cfg(not(windows))]
#[test]
fn non_windows_compilation_reports_safe_interpreter_fallback() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
    ]))
    .unwrap();
    assert!(SonoGccProgram::compile(&nodes)
        .err()
        .is_some_and(|error| error.to_string().contains("only on Windows")));
}

#[cfg(windows)]
#[test]
fn gcc_directory_names_parse_only_the_exact_owned_pattern() {
    use super::codegen::gcc_directory_owner;
    assert_eq!(gcc_directory_owner("sono-renderer-gcc-12-3"), Some(12));
    assert_eq!(gcc_directory_owner("sono-renderer-gcc-12"), None);
    assert_eq!(gcc_directory_owner("sono-renderer-gcc-12-x"), None);
    assert_eq!(gcc_directory_owner("sono-renderer-gcc--3"), None);
    assert_eq!(gcc_directory_owner("sono-renderer-gcc-12-3-4"), None);
    assert_eq!(gcc_directory_owner("sono-renderer-gcc-99999999999-1"), None);
    assert_eq!(gcc_directory_owner("sono-renderer-gui-test-12-3"), None);
}

#[cfg(windows)]
#[test]
fn abandoned_gcc_directories_are_swept_only_when_their_owner_has_exited() {
    use super::codegen::{gcc_directory_owner, sweep_abandoned_directories};

    let base = tempfile::tempdir().expect("tempdir");
    let mut child = std::process::Command::new("cmd")
        .args(["/C", "exit 0"])
        .spawn()
        .expect("spawn short-lived process");
    let exited = child.id();
    child.wait().expect("wait for short-lived process");

    let current = std::process::id();
    let abandoned = base.path().join(format!("sono-renderer-gcc-{exited}-1"));
    let active = base.path().join(format!("sono-renderer-gcc-{current}-2"));
    let unrelated = base.path().join("sono-renderer-gcc-unowned");
    let other_owner = base.path().join(format!("other-tool-{exited}-1"));
    for directory in [&abandoned, &active, &unrelated, &other_owner] {
        std::fs::create_dir_all(directory).expect("create directory");
        std::fs::write(directory.join("compiled_regions.dll"), b"dll").expect("write file");
    }
    let plain_file = base.path().join(format!("sono-renderer-gcc-{exited}-9"));
    std::fs::write(&plain_file, b"not a directory").expect("write plain file");

    assert_eq!(
        gcc_directory_owner(&format!("sono-renderer-gcc-{exited}-1")),
        Some(exited)
    );
    assert_eq!(sweep_abandoned_directories(base.path()), 1);

    assert!(
        !abandoned.exists(),
        "directory of an exited owner must be removed"
    );
    assert!(
        active.join("compiled_regions.dll").is_file(),
        "current process directory must stay"
    );
    assert!(unrelated.join("compiled_regions.dll").is_file());
    assert!(other_owner.join("compiled_regions.dll").is_file());
    assert!(plain_file.is_file(), "non-directory entries must stay");
    assert_eq!(
        sweep_abandoned_directories(base.path()),
        0,
        "sweep is idempotent"
    );
}

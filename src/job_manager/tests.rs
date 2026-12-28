use super::*;
use tempfile::TempDir;

fn config(root: &Path, output_name: &str) -> RenderConfig {
    let engine = root.join("engine.zip");
    let resources = root.join("resources.scp");
    let level = root.join("level.data");
    fs::write(&engine, b"engine").unwrap();
    fs::write(&resources, b"resources").unwrap();
    fs::write(&level, b"level").unwrap();
    let mut config = RenderConfig::default();
    config.engine = engine;
    config.resources = resources;
    config.level = level;
    config.layers.bgm = false;
    config.output = Some(root.join(output_name));
    config
}

fn manager(dir: &TempDir, config: JobManagerConfig) -> RenderJobManager {
    RenderJobManager::open_at(dir.path().join("jobs.json"), config).unwrap()
}

#[test]
fn submission_uses_unique_ids_snapshots_config_and_reserves_output() {
    let dir = tempfile::tempdir().unwrap();
    let manager = manager(&dir, JobManagerConfig::default());
    let mut submitted = config(dir.path(), "result.mp4");
    submitted.width = 854;
    let first = manager.enqueue(submitted.clone(), None).unwrap();
    submitted.width = 640;
    assert_eq!(manager.inspect(&first).unwrap().config.width, 854);
    assert!(!first.contains("result.mp4"));
    assert!(manager
        .enqueue(config(dir.path(), "./result.mp4"), None)
        .is_err());
    let second = manager
        .enqueue(config(dir.path(), "another.mp4"), None)
        .unwrap();
    assert_ne!(first, second);
}

#[test]
fn output_collision_is_checked_against_existing_files_and_queued_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let manager = manager(&dir, JobManagerConfig::default());
    let output = dir.path().join("present.mp4");
    fs::write(&output, b"keep me").unwrap();
    assert!(manager
        .enqueue(config(dir.path(), "present.mp4"), None)
        .is_err());
    assert_eq!(fs::read(output).unwrap(), b"keep me");
}

#[test]
fn separate_gui_and_cli_managers_merge_queue_updates_and_remote_cancel_requests() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let gui = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let cli = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let first = gui.enqueue(config(dir.path(), "gui.mp4"), None).unwrap();
    let second = cli.enqueue(config(dir.path(), "cli.mp4"), None).unwrap();
    assert_eq!(gui.jobs().unwrap().len(), 2);
    assert_eq!(cli.jobs().unwrap().len(), 2);

    {
        let mut state = gui.shared.state.lock().unwrap();
        let active = find_job_mut(&mut state, &first).unwrap();
        active.state = JobState::Rendering;
        active.worker_process_id = Some(std::process::id());
        touch(active);
        save_queue(&path, &state).unwrap();
    }
    cli.cancel(&first).unwrap();
    assert!(gui.inspect(&first).unwrap().cancellation_requested);
    cli.cancel(&second).unwrap();
    assert_eq!(gui.inspect(&second).unwrap().state, JobState::Cancelled);
}

#[test]
fn queue_controls_cancel_clear_reorder_and_reject_invalid_transitions() {
    let dir = tempfile::tempdir().unwrap();
    let manager = manager(&dir, JobManagerConfig::default());
    let first = manager
        .enqueue(config(dir.path(), "one.mp4"), None)
        .unwrap();
    let second = manager
        .enqueue(config(dir.path(), "two.mp4"), None)
        .unwrap();
    let third = manager
        .enqueue(config(dir.path(), "three.mp4"), None)
        .unwrap();
    manager.reorder(&third, 0).unwrap();
    assert_eq!(manager.jobs().unwrap()[0].id, third);
    manager.cancel(&second).unwrap();
    assert_eq!(manager.inspect(&second).unwrap().state, JobState::Cancelled);
    assert!(manager.retry(&second).is_err());
    assert!(manager.remove(&first).is_err());
    assert_eq!(manager.cancel_queued().unwrap(), 2);
    assert_eq!(manager.clear_terminal().unwrap(), 3);
    assert!(manager.jobs().unwrap().is_empty());
}

#[test]
fn cancelled_attempt_is_durable_and_independent_of_terminal_queue_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let manager = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let mut submitted = config(dir.path(), "cancelled.mp4");
    submitted.notifications.discord.bot_token_env = "eyJhbGciOi.secret.value".into();
    let id = manager.enqueue(submitted, None).unwrap();
    manager.cancel(&id).unwrap();

    let history = manager.history_store().unwrap();
    let page = history.list(&crate::render_history::HistoryQuery::default());
    assert_eq!(page.entries.len(), 1);
    let record = &page.entries[0];
    assert_eq!(record.job_id, id);
    assert_eq!(
        record.status,
        crate::render_history::HistoryStatus::Cancelled
    );
    assert_eq!(
        record.config_snapshot.notifications.discord.bot_token_env,
        crate::notifications::DiscordNotificationConfig::default().bot_token_env
    );
    assert_eq!(manager.clear_terminal().unwrap(), 1);
    assert!(manager.jobs().unwrap().is_empty());
    assert_eq!(
        history
            .list(&crate::render_history::HistoryQuery::default())
            .entries
            .len(),
        1
    );
}

#[test]
fn startup_backfills_a_terminal_attempt_without_creating_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let manager = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let id = manager
        .enqueue(config(dir.path(), "cancel-before-history.mp4"), None)
        .unwrap();
    {
        let mut state = manager.shared.state.lock().unwrap();
        let job = find_job_mut(&mut state, &id).unwrap();
        job.state = JobState::Failed;
        job.attempt = 1;
        job.finished_unix_time_ms = Some(unix_time_ms());
        job.diagnostic = Some("simulated process result".into());
        touch(job);
        save_queue(&path, &state).unwrap();
    }
    let store = manager.history_store().unwrap();
    assert!(store
        .list(&crate::render_history::HistoryQuery::default())
        .entries
        .is_empty());
    drop(manager);

    let recovered = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let entries = recovered
        .history_store()
        .unwrap()
        .list(&crate::render_history::HistoryQuery::default())
        .entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].job_id, id);
    assert_eq!(
        entries[0].status,
        crate::render_history::HistoryStatus::Failed
    );
    drop(recovered);
    let reopened = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    assert_eq!(
        reopened
            .history_store()
            .unwrap()
            .list(&crate::render_history::HistoryQuery::default())
            .entries
            .len(),
        1
    );
}

#[test]
fn history_rerender_submission_uses_a_new_job_and_preserves_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let manager = manager(&dir, JobManagerConfig::default());
    let original = manager
        .enqueue(config(dir.path(), "original.mp4"), None)
        .unwrap();
    {
        let mut state = manager.shared.state.lock().unwrap();
        let job = find_job_mut(&mut state, &original).unwrap();
        job.state = JobState::Completed;
        job.attempt = 1;
        job.started_unix_time_ms = Some(unix_time_ms().saturating_sub(100));
        job.finished_unix_time_ms = Some(unix_time_ms());
        touch(job);
        save_queue(manager.store_path(), &state).unwrap();
    }
    let history = manager.history_store().unwrap();
    history
        .save_attempt(&manager.inspect(&original).unwrap())
        .unwrap();
    let entry = history
        .list(&crate::render_history::HistoryQuery::default())
        .entries
        .remove(0);
    let mut rerender = entry.config_snapshot.clone();
    rerender.output = Some(dir.path().join("rerendered.mp4"));
    let new_id = manager
        .enqueue_with_metadata(
            rerender.clone(),
            None,
            None,
            RenderJobMetadata {
                project_path: entry.project_path.clone(),
                original_job_id: Some(entry.job_id.clone()),
                rerendered_from_history_id: Some(entry.id.clone()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_ne!(new_id, original);
    let queued = manager.inspect(&new_id).unwrap();
    assert_eq!(queued.config, rerender);
    assert_eq!(
        queued.rerendered_from_history_id.as_deref(),
        Some(entry.id.as_str())
    );
    assert_eq!(queued.original_job_id.as_deref(), Some(original.as_str()));
}

#[test]
fn retries_retain_diagnostics_and_recovery_never_marks_unconfirmed_success() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let manager = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let id = manager
        .enqueue(config(dir.path(), "retry.mp4"), None)
        .unwrap();
    {
        let mut state = manager.shared.state.lock().unwrap();
        let job = find_job_mut(&mut state, &id).unwrap();
        job.state = JobState::Failed;
        job.failure_kind = Some(JobFailureKind::Renderer);
        job.diagnostic = Some("test failure".into());
        touch(job);
        save_queue(&path, &state).unwrap();
    }
    manager.retry(&id).unwrap();
    let retry = manager.inspect(&id).unwrap();
    assert_eq!(retry.state, JobState::Queued);
    assert_eq!(retry.previous_attempt_diagnostics, ["test failure"]);
    {
        let mut state = manager.shared.state.lock().unwrap();
        let job = find_job_mut(&mut state, &id).unwrap();
        job.state = JobState::Rendering;
        job.worker_process_id = None;
        job.progress = Some(ExportProgress {
            phase: ExportPhase::Rendering,
            completed_frames: 2,
            total_frames: Some(10),
            percentage: Some(20.0),
            elapsed_seconds: 1.0,
            frames_per_second: Some(2.0),
            eta_seconds: Some(4.0),
        });
        touch(job);
        save_queue(&path, &state).unwrap();
    }
    drop(manager);
    let recovered = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let job = recovered.inspect(&id).unwrap();
    assert_eq!(job.state, JobState::Failed);
    assert_eq!(job.failure_kind, Some(JobFailureKind::Interrupted));
    assert!(job
        .diagnostic
        .as_deref()
        .unwrap()
        .contains("completion was confirmed"));
    assert_eq!(job.progress.unwrap().completed_frames, 2);
}

#[test]
fn scheduler_selects_priority_but_ages_old_low_priority_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = PersistedQueue::default();
    for (priority, name, order) in [
        (JobPriority::High, "high.mp4", 1),
        (JobPriority::Normal, "normal.mp4", 2),
        (JobPriority::Low, "low.mp4", 3),
    ] {
        let mut job = RenderJob {
            id: name.into(),
            profile_id: None,
            profile_name: None,
            project_path: None,
            original_job_id: None,
            retried_from_history_id: None,
            rerendered_from_history_id: None,
            reproduced_from_manifest_sha256: None,
            state: JobState::Queued,
            priority,
            queue_order: order,
            updated_unix_time_ns: unix_time_ns(),
            submitted_unix_time_ms: unix_time_ms(),
            started_unix_time_ms: None,
            worker_process_id: None,
            finished_unix_time_ms: None,
            attempt: 0,
            previous_attempt_diagnostics: Vec::new(),
            renderer_version: env!("CARGO_PKG_VERSION").into(),
            config: config(dir.path(), name),
            execution_backend: "CPU; Sono VM".into(),
            progress: None,
            outcome: None,
            diagnostic_report: None,
            logs: Vec::new(),
            diagnostic: None,
            failure_kind: None,
            cancellation_requested: false,
            staging_path_owned: false,
            history_persisted: false,
            overwrite_confirmed: false,
        };
        push_log(&mut job, "queued");
        state.jobs.push(job);
    }
    let mut legacy_job = serde_json::to_value(&state.jobs[0]).unwrap();
    legacy_job
        .as_object_mut()
        .unwrap()
        .remove("diagnostic_report");
    let migrated: RenderJob = serde_json::from_value(legacy_job).unwrap();
    assert!(migrated.diagnostic_report.is_none());
    assert_eq!(state.jobs[next_queued_job(&state).unwrap()].id, "high.mp4");
    state.jobs[2].submitted_unix_time_ms = unix_time_ms().saturating_sub(8_000_000);
    assert_eq!(state.jobs[next_queued_job(&state).unwrap()].id, "low.mp4");
}

#[test]
fn manager_configuration_is_validated_and_defaults_conservatively() {
    assert_eq!(JobManagerConfig::default().max_concurrent_jobs, 1);
    assert!(JobManagerConfig {
        max_concurrent_jobs: 0,
        ..Default::default()
    }
    .validate()
    .is_err());
    assert!(JobManagerConfig {
        max_concurrent_jobs: crate::job_config::MAX_WORKERS + 1,
        ..Default::default()
    }
    .validate()
    .is_err());
}

#[test]
fn confirmed_overwrite_replaces_output_only_at_publish_and_unconfirmed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("replace.mp4");
    let staged = dir.path().join(".replace.test.partial.mp4");
    fs::write(&output, b"old bytes").unwrap();
    fs::write(&staged, b"new bytes").unwrap();
    assert!(publish_output(&staged, &output, false).is_err());
    assert_eq!(fs::read(&output).unwrap(), b"old bytes");
    assert!(staged.exists());
    publish_output(&staged, &output, true).unwrap();
    assert_eq!(fs::read(&output).unwrap(), b"new bytes");
    assert!(!staged.exists());
}

#[test]
fn queue_refuses_existing_output_without_confirmation_and_failed_render_keeps_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let manager = manager(&dir, JobManagerConfig::default());
    let submitted = config(dir.path(), "kept.mp4");
    let output = submitted.output.clone().unwrap();
    fs::write(&output, b"previous video").unwrap();
    assert!(manager.enqueue(submitted.clone(), None).is_err());
    let level = submitted.level.clone();
    let id = manager
        .enqueue_with_confirmed_overwrite(submitted, None, None, RenderJobMetadata::default())
        .unwrap();
    assert!(manager.inspect(&id).unwrap().overwrite_confirmed);
    // Removing an input after submission makes the queued render fail before
    // any frame is produced, so the confirmed publish step is never reached.
    fs::remove_file(&level).unwrap();
    // Workers only run after `start`; the job is still queued until now.
    manager.start().unwrap();
    manager.wait_until_idle().unwrap();
    assert_eq!(manager.inspect(&id).unwrap().state, JobState::Failed);
    assert_eq!(fs::read(&output).unwrap(), b"previous video");
}

#[test]
fn retry_clears_overwrite_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let manager = RenderJobManager::open_at(&path, JobManagerConfig::default()).unwrap();
    let id = manager
        .enqueue_with_confirmed_overwrite(
            config(dir.path(), "confirmed-retry.mp4"),
            None,
            None,
            RenderJobMetadata::default(),
        )
        .unwrap();
    {
        let mut state = manager.shared.state.lock().unwrap();
        let job = find_job_mut(&mut state, &id).unwrap();
        job.state = JobState::Failed;
        touch(job);
        save_queue(&path, &state).unwrap();
    }
    manager.retry(&id).unwrap();
    assert!(!manager.inspect(&id).unwrap().overwrite_confirmed);
}

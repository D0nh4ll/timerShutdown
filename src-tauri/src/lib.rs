mod net_time;
mod shutdown_ctrl;

use net_time::InternetTimeClient;
use serde::Serialize;
use serde_json::Value;
use shutdown_ctrl::{
    cancel_windows_shutdown, compute_scheduled_target, execute_shutdown, ActiveTask, TimerMode,
};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::State;

#[derive(Clone, Serialize)]
struct ActiveTaskDto {
    mode: TimerMode,
    target_utc_ts: f64,
    total_seconds: f64,
    remaining_seconds: f64,
    progress: f64,
    force_close: bool,
    dry_run: bool,
    tz_offset_hours: f64,
}

#[derive(Clone, Serialize)]
struct ShutdownEventDto {
    ok: bool,
    message: String,
    dry_run: bool,
}

#[derive(Clone, Serialize)]
struct BackendStateDto {
    synced: bool,
    utc_ts: Option<f64>,
    last_error: Option<String>,
    sync_info: Option<net_time::SyncResult>,
    sources: Vec<net_time::TimeSourceState>,
    active_task: Option<ActiveTaskDto>,
    shutdown_event: Option<ShutdownEventDto>,
}

struct BackendCore {
    time_client: InternetTimeClient,
    task_lock: Mutex<TaskHolder>,
}

struct TaskHolder {
    active_task: Option<ActiveTask>,
    last_shutdown_event: Option<ShutdownEventDto>,
}

impl BackendCore {
    fn new() -> Arc<Self> {
        let core = Arc::new(Self {
            time_client: InternetTimeClient::new(),
            task_lock: Mutex::new(TaskHolder {
                active_task: None,
                last_shutdown_event: None,
            }),
        });

        let bg = Arc::clone(&core);
        thread::spawn(move || {
            // Test all 8 time sources on startup
            let _ = bg.time_client.test_all_sources();
            let mut last_attempt = Instant::now();
            loop {
                let age = bg.time_client.sync_age_seconds();
                let need_sync = age.map(|a| a >= 30.0).unwrap_or(true);
                if need_sync && last_attempt.elapsed() >= Duration::from_secs(10) {
                    last_attempt = Instant::now();
                    let _ = bg.time_client.sync_now();
                }
                bg.check_shutdown_trigger();
                thread::sleep(Duration::from_millis(250));
            }
        });

        core
    }

    fn check_shutdown_trigger(&self) {
        let mut guard = self.task_lock.lock().unwrap();
        let Some(task) = guard.active_task.as_ref() else {
            return;
        };
        let Some(utc_ts) = self.time_client.utc_timestamp() else {
            return;
        };
        if task.remaining_seconds(utc_ts) > 0.0 {
            return;
        }
        let task = guard.active_task.take().unwrap();
        let (ok, message) = execute_shutdown(task.force_close, task.dry_run);
        guard.last_shutdown_event = Some(ShutdownEventDto {
            ok,
            message,
            dry_run: task.dry_run,
        });
    }

    fn get_state(&self) -> BackendStateDto {
        self.check_shutdown_trigger();
        let utc_ts = self.time_client.utc_timestamp();
        let sync_info = self.time_client.last_sync_info();
        let sources = self.time_client.get_sources_snapshot();

        let mut guard = self.task_lock.lock().unwrap();
        let active_task = match (&guard.active_task, utc_ts) {
            (Some(task), Some(ts)) => Some(ActiveTaskDto {
                mode: task.mode.clone(),
                target_utc_ts: task.target_utc_ts,
                total_seconds: task.total_seconds,
                remaining_seconds: task.remaining_seconds(ts),
                progress: task.progress(ts),
                force_close: task.force_close,
                dry_run: task.dry_run,
                tz_offset_hours: task.tz_offset_hours,
            }),
            _ => None,
        };
        let shutdown_event = guard.last_shutdown_event.take();

        BackendStateDto {
            synced: self.time_client.is_synced(),
            utc_ts,
            last_error: self.time_client.last_error(),
            sync_info,
            sources,
            active_task,
            shutdown_event,
        }
    }

    fn handle_command(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        match cmd {
            "get_state" => serde_json::to_value(self.get_state()).map_err(|e| e.to_string()),

            "sync_now" => {
                self.time_client.sync_now()?;
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "test_all_sources" => {
                let _ = self.time_client.test_all_sources();
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "calibrate_local_time" => {
                let id = args
                    .get("source_id")
                    .and_then(|v| v.as_str())
                    .ok_or("Missing source_id")?;
                let msg = self.time_client.calibrate_local_time(id)?;
                let state = self.get_state();
                Ok(serde_json::json!({ "state": state, "message": msg }))
            }

            "toggle_source" => {
                let id = args
                    .get("source_id")
                    .and_then(|v| v.as_str())
                    .ok_or("Missing source_id")?;
                let enabled = args
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .ok_or("Missing enabled")?;
                self.time_client.set_source_enabled(id, enabled);
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "move_source" => {
                let id = args
                    .get("source_id")
                    .and_then(|v| v.as_str())
                    .ok_or("Missing source_id")?;
                let delta = args
                    .get("delta")
                    .and_then(|v| v.as_i64())
                    .ok_or("Missing delta")? as i32;
                self.time_client.move_source(id, delta);
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "reorder_sources" => {
                let ids: Vec<String> = args
                    .get("ordered_ids")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                self.time_client.set_source_order(&ids);
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "start_task" => {
                if !self.time_client.is_synced() {
                    self.time_client.sync_now()?;
                }
                let utc_ts = self
                    .time_client
                    .utc_timestamp()
                    .ok_or("互联网时间尚未同步，无法创建任务")?;

                let tz_offset = args
                    .get("tz_offset_hours")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(8.0);
                let mode_str = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scheduled");
                let h = args.get("hour").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let m = args.get("minute").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let s = args.get("second").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let force_close = args
                    .get("force_close")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let dry_run = args
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                let (mode, target_utc_ts, total_seconds) = if mode_str == "scheduled" {
                    let day_mode = args
                        .get("day_mode")
                        .and_then(|v| v.as_str())
                        .unwrap_or("auto");
                    let (t_ts, dur) =
                        compute_scheduled_target(utc_ts, tz_offset, h, m, s, day_mode)?;
                    (TimerMode::Scheduled, t_ts, dur)
                } else {
                    let dur = (h * 3600 + m * 60 + s) as f64;
                    if dur <= 0.0 {
                        return Err("倒计时时长必须大于 0 秒".to_string());
                    }
                    (TimerMode::Countdown, utc_ts + dur, dur)
                };

                {
                    let mut guard = self.task_lock.lock().unwrap();
                    guard.last_shutdown_event = None;
                    guard.active_task = Some(ActiveTask {
                        mode,
                        target_utc_ts,
                        total_seconds,
                        force_close,
                        dry_run,
                        tz_offset_hours: tz_offset,
                    });
                }

                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            "cancel_task" => {
                {
                    let mut guard = self.task_lock.lock().unwrap();
                    guard.active_task = None;
                    guard.last_shutdown_event = None;
                }
                cancel_windows_shutdown();
                serde_json::to_value(self.get_state()).map_err(|e| e.to_string())
            }

            other => Err(format!("Unknown command: {other}")),
        }
    }
}

struct AppState {
    core: Arc<BackendCore>,
}

#[tauri::command]
fn backend_call(state: State<'_, AppState>, cmd: String, args: Value) -> Result<Value, String> {
    state.core.handle_command(&cmd, &args)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let core = BackendCore::new();
    tauri::Builder::default()
        .manage(AppState { core })
        .invoke_handler(tauri::generate_handler![backend_call])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

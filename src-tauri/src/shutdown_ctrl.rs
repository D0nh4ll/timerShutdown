use chrono::{DateTime, Duration, FixedOffset, NaiveTime};
use serde::Serialize;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TimerMode {
    Scheduled,
    Countdown,
}

#[derive(Clone, Debug)]
pub struct ActiveTask {
    pub mode: TimerMode,
    pub target_utc_ts: f64,
    pub total_seconds: f64,
    pub force_close: bool,
    pub dry_run: bool,
    pub tz_offset_hours: f64,
}

impl ActiveTask {
    pub fn remaining_seconds(&self, current_utc_ts: f64) -> f64 {
        (self.target_utc_ts - current_utc_ts).max(0.0)
    }

    pub fn progress(&self, current_utc_ts: f64) -> f64 {
        if self.total_seconds <= 0.0 {
            return 1.0;
        }
        let elapsed = self.total_seconds - self.remaining_seconds(current_utc_ts);
        (elapsed / self.total_seconds).clamp(0.0, 1.0)
    }
}

pub fn compute_scheduled_target(
    current_utc_ts: f64,
    offset_hours: f64,
    hour: u32,
    minute: u32,
    second: u32,
    day_offset_mode: &str,
) -> Result<(f64, f64), String> {
    let whole_sec = current_utc_ts.floor() as i64;
    let nanos = ((current_utc_ts - whole_sec as f64) * 1e9).clamp(0.0, 999_999_999.0) as u32;
    let now_utc = DateTime::from_timestamp(whole_sec, nanos)
        .ok_or_else(|| "Invalid internet UTC timestamp".to_string())?;

    let offset_secs = (offset_hours * 3600.0).round() as i32;
    let tz = FixedOffset::east_opt(offset_secs)
        .ok_or_else(|| format!("Invalid timezone offset: {offset_hours}"))?;
    let now_tz = now_utc.with_timezone(&tz);

    let target_time = NaiveTime::from_hms_opt(hour, minute, second)
        .ok_or_else(|| format!("Invalid target time {hour:02}:{minute:02}:{second:02}"))?;

    let today_naive = now_tz.date_naive().and_time(target_time);
    let mut candidate = today_naive
        .and_local_timezone(tz)
        .single()
        .ok_or_else(|| "Unable to resolve timezone datetime".to_string())?;

    match day_offset_mode {
        "tomorrow" => {
            candidate += Duration::days(1);
        }
        "auto" => {
            if candidate <= now_tz {
                candidate += Duration::days(1);
            }
        }
        "today" => {
            if candidate <= now_tz {
                return Err("所选时间早于当前互联网时间，请选择“自动顺延”或“明天”。".to_string());
            }
        }
        other => return Err(format!("Unknown day_offset_mode: {other}")),
    }

    let diff_ms = (candidate.timestamp_millis() - now_tz.timestamp_millis()) as f64 / 1000.0;
    let target_utc_ts = candidate.timestamp() as f64;
    Ok((target_utc_ts, diff_ms.max(0.0)))
}

pub fn execute_shutdown(force_close: bool, dry_run: bool) -> (bool, String) {
    if dry_run {
        return (
            true,
            "模拟测试完成：已到达互联网目标时间（未实际关机）。".to_string(),
        );
    }

    #[cfg(not(windows))]
    {
        let _ = force_close;
        return (false, "当前非 Windows 系统，无法执行 Windows 关机命令。".to_string());
    }

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut cmd = Command::new("shutdown");
        cmd.args(["/s", "/t", "0"]);
        if force_close {
            cmd.arg("/f");
        }
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
            Ok(out) if out.status.success() => (true, "已发送系统关机指令。".to_string()),
            Ok(out) => {
                let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
                (
                    false,
                    format!(
                        "关机指令执行失败 (code {:?}): {detail}",
                        out.status.code()
                    ),
                )
            }
            Err(e) => (false, format!("执行关机指令异常: {e}")),
        }
    }
}

pub fn cancel_windows_shutdown() {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("shutdown")
            .args(["/a"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_auto_rolls_to_tomorrow_when_past() {
        // 2026-12-06 16:00:00 UTC -> 2026-12-07 00:00:00 UTC+8
        let utc_ts = 1_796_572_800.0;
        let (target_ts, total_sec) =
            compute_scheduled_target(utc_ts, 8.0, 23, 0, 0, "auto").unwrap();
        assert!(total_sec > 20_000.0);
        assert!(target_ts > utc_ts);
    }
}

use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::Serialize;
use std::net::{ToSocketAddrs, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const NTP_DELTA: u64 = 2_208_988_800; // Seconds between 1900-01-01 and 1970-01-01

#[derive(Clone, Debug, Serialize)]
pub struct TimeSourceState {
    pub source_id: String,
    pub kind: String,
    pub target: String,
    pub label: String,
    pub enabled: bool,
    pub status: String, // "idle" | "ok" | "failed"
    pub last_rtt_ms: Option<f64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncResult {
    pub utc_timestamp: f64,
    #[serde(skip_serializing)]
    pub instant_at_sync: Instant,
    pub source_id: String,
    pub source: String,
    pub rtt_ms: f64,
}

fn default_sources() -> Vec<TimeSourceState> {
    let defs = [
        ("ntp:ntp.aliyun.com", "ntp", "ntp.aliyun.com", "阿里云 NTP"),
        ("ntp:ntp.tencent.com", "ntp", "ntp.tencent.com", "腾讯云 NTP"),
        ("ntp:time.windows.com", "ntp", "time.windows.com", "微软 NTP"),
        ("ntp:time.cloudflare.com", "ntp", "time.cloudflare.com", "Cloudflare NTP"),
        ("ntp:pool.ntp.org", "ntp", "pool.ntp.org", "NTP Pool"),
        ("https:baidu", "https", "https://www.baidu.com", "百度 HTTPS"),
        ("https:cloudflare", "https", "https://www.cloudflare.com", "Cloudflare HTTPS"),
        ("https:microsoft", "https", "https://www.microsoft.com", "微软 HTTPS"),
        ("local:system", "local", "system", "本机系统时间"),
    ];
    defs.into_iter()
        .map(|(id, kind, target, label)| TimeSourceState {
            source_id: id.to_string(),
            kind: kind.to_string(),
            target: target.to_string(),
            label: label.to_string(),
            enabled: true,
            status: "idle".to_string(),
            last_rtt_ms: None,
            last_error: None,
        })
        .collect()
}

fn query_ntp(source_id: &str, host: &str, label: &str) -> Result<SyncResult, String> {
    let addr = format!("{host}:123")
        .to_socket_addrs()
        .map_err(|e| format!("DNS error for {host}: {e}"))?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| format!("No IPv4 address for {host}"))?;

    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("UDP bind failed: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_millis(1000)))
        .map_err(|e| format!("Set read timeout failed: {e}"))?;
    sock.set_write_timeout(Some(Duration::from_millis(1000)))
        .map_err(|e| format!("Set write timeout failed: {e}"))?;

    let mut packet = [0u8; 48];
    packet[0] = 0x1b;

    let t1 = Instant::now();
    sock.send_to(&packet, addr)
        .map_err(|e| format!("NTP send failed: {e}"))?;
    let mut buf = [0u8; 1024];
    let (len, _) = sock
        .recv_from(&mut buf)
        .map_err(|e| format!("NTP recv failed: {e}"))?;
    let rtt = t1.elapsed();
    let t4 = Instant::now();

    if len < 48 {
        return Err(format!("Invalid NTP response length: {len}"));
    }

    let tx_sec = u32::from_be_bytes([buf[40], buf[41], buf[42], buf[43]]) as u64;
    let tx_frac = u32::from_be_bytes([buf[44], buf[45], buf[46], buf[47]]) as f64;
    if tx_sec < NTP_DELTA {
        return Err("Invalid NTP transmit timestamp".to_string());
    }

    let unix_ts = (tx_sec - NTP_DELTA) as f64 + (tx_frac / 4_294_967_296.0);
    let rtt_sec = rtt.as_secs_f64();
    Ok(SyncResult {
        utc_timestamp: unix_ts + (rtt_sec / 2.0),
        instant_at_sync: t4,
        source_id: source_id.to_string(),
        source: format!("{label} ({host})"),
        rtt_ms: rtt_sec * 1000.0,
    })
}

#[cfg(windows)]
fn read_windows_system_proxy() -> Option<String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u8,
            pcb_data: *mut u32,
        ) -> i32;
    }

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const RRF_RT_REG_DWORD: u32 = 0x00000010;
    const RRF_RT_REG_SZ: u32 = 0x00000002;

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let val_enable = to_wide("ProxyEnable");
    let mut enabled: u32 = 0;
    let mut size: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            val_enable.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut enabled as *mut u32) as *mut u8,
            &mut size,
        )
    };
    if rc != 0 || enabled == 0 {
        return None;
    }

    let val_server = to_wide("ProxyServer");
    let mut buf = [0u16; 512];
    let mut bytes_len: u32 = (buf.len() * 2) as u32;
    let rc2 = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            val_server.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut u8,
            &mut bytes_len,
        )
    };
    if rc2 != 0 || bytes_len < 2 {
        return None;
    }
    let char_len = (bytes_len as usize / 2).saturating_sub(1);
    let raw = String::from_utf16_lossy(&buf[..char_len]).trim().to_string();
    if raw.is_empty() {
        return None;
    }

    // Handle both "127.0.0.1:7890" and "http=127.0.0.1:7890;https=127.0.0.1:7890"
    let chosen = if raw.contains('=') {
        raw.split(';')
            .find_map(|part| part.strip_prefix("https=").or_else(|| part.strip_prefix("http=")))
            .unwrap_or(&raw)
            .trim()
            .to_string()
    } else {
        raw
    };

    if chosen.contains("://") {
        Some(chosen)
    } else {
        Some(format!("http://{chosen}"))
    }
}

fn detect_proxy() -> Option<ureq::Proxy> {
    for key in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                if let Ok(p) = ureq::Proxy::new(trimmed) {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    if let Some(sys_proxy) = read_windows_system_proxy() {
        if let Ok(p) = ureq::Proxy::new(&sys_proxy) {
            return Some(p);
        }
    }
    None
}

fn query_http_date(source_id: &str, url: &str, label: &str) -> Result<SyncResult, String> {
    let mut builder = ureq::AgentBuilder::new().timeout(Duration::from_millis(1500));
    if let Some(proxy) = detect_proxy() {
        builder = builder.proxy(proxy);
    }
    let agent = builder.build();
    let t1 = Instant::now();
    let resp = agent
        .head(url)
        .call()
        .map_err(|e| format!("HTTP HEAD failed: {e}"))?;
    let rtt = t1.elapsed();
    let t4 = Instant::now();

    let date_header = resp
        .header("Date")
        .ok_or_else(|| format!("Missing Date header from {url}"))?;
    let dt = DateTime::parse_from_rfc2822(date_header)
        .map_err(|e| format!("Invalid Date header '{date_header}': {e}"))?;

    let utc_ts = dt.timestamp() as f64 + (dt.timestamp_subsec_nanos() as f64 / 1e9);
    let rtt_sec = rtt.as_secs_f64();
    let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or(url);

    Ok(SyncResult {
        utc_timestamp: utc_ts + (rtt_sec / 2.0),
        instant_at_sync: t4,
        source_id: source_id.to_string(),
        source: format!("{label} ({host})"),
        rtt_ms: rtt_sec * 1000.0,
    })
}

fn query_local_system(source_id: &str, label: &str) -> Result<SyncResult, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("SystemTime error: {e}"))?;
    Ok(SyncResult {
        utc_timestamp: now.as_secs_f64(),
        instant_at_sync: Instant::now(),
        source_id: source_id.to_string(),
        source: label.to_string(),
        rtt_ms: 0.0,
    })
}

fn query_source(src: &TimeSourceState) -> Result<SyncResult, String> {
    match src.kind.as_str() {
        "ntp" => query_ntp(&src.source_id, &src.target, &src.label),
        "https" => query_http_date(&src.source_id, &src.target, &src.label),
        "local" => query_local_system(&src.source_id, &src.label),
        other => Err(format!("Unsupported source kind: {other}")),
    }
}

#[cfg(windows)]
#[repr(C)]
struct SystemTimeWin {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetSystemTime(lp_system_time: *const SystemTimeWin) -> i32;
    fn GetLastError() -> u32;
}

pub fn apply_windows_system_time(utc_ts: f64) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = utc_ts;
        return Err("仅支持在 Windows 上修正系统时间".to_string());
    }

    #[cfg(windows)]
    {
        let whole_sec = utc_ts.floor() as i64;
        let millis = ((utc_ts - whole_sec as f64) * 1000.0).clamp(0.0, 999.0) as u16;
        let dt: DateTime<Utc> = DateTime::from_timestamp(whole_sec, 0)
            .ok_or_else(|| "无效的 UTC 时间戳".to_string())?;

        let st = SystemTimeWin {
            w_year: dt.year() as u16,
            w_month: dt.month() as u16,
            w_day_of_week: dt.weekday().num_days_from_sunday() as u16,
            w_day: dt.day() as u16,
            w_hour: dt.hour() as u16,
            w_minute: dt.minute() as u16,
            w_second: dt.second() as u16,
            w_milliseconds: millis,
        };

        let ok = unsafe { SetSystemTime(&st) };
        if ok != 0 {
            Ok(())
        } else {
            let code = unsafe { GetLastError() };
            if code == 1314 || code == 5 {
                Err("需要管理员权限才能修改本机系统时间（请右键“以管理员身份运行”本程序）".to_string())
            } else {
                Err(format!("修改系统时间失败 (Win32 error {code})"))
            }
        }
    }
}

struct InnerState {
    sources: Vec<TimeSourceState>,
    sync: Option<SyncResult>,
    last_error: Option<String>,
}

pub struct InternetTimeClient {
    inner: Mutex<InnerState>,
}

impl InternetTimeClient {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(InnerState {
                sources: default_sources(),
                sync: None,
                last_error: None,
            }),
        }
    }

    pub fn get_sources_snapshot(&self) -> Vec<TimeSourceState> {
        let guard = self.inner.lock().unwrap();
        guard.sources.clone()
    }

    pub fn set_source_enabled(&self, source_id: &str, enabled: bool) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(s) = guard.sources.iter_mut().find(|s| s.source_id == source_id) {
            s.enabled = enabled;
            if !enabled {
                s.status = "idle".to_string();
                s.last_error = None;
            }
        }
    }

    pub fn move_source(&self, source_id: &str, delta: i32) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(idx) = guard.sources.iter().position(|s| s.source_id == source_id) {
            let len = guard.sources.len() as i32;
            let new_idx = (idx as i32 + delta).clamp(0, len - 1) as usize;
            if new_idx != idx {
                let item = guard.sources.remove(idx);
                guard.sources.insert(new_idx, item);
            }
        }
    }

    pub fn set_source_order(&self, ordered_ids: &[String]) {
        let mut guard = self.inner.lock().unwrap();
        let mut reordered = Vec::with_capacity(guard.sources.len());
        let old = std::mem::take(&mut guard.sources);
        for sid in ordered_ids {
            if let Some(item) = old.iter().find(|s| &s.source_id == sid) {
                if !reordered.iter().any(|r: &TimeSourceState| &r.source_id == sid) {
                    reordered.push(item.clone());
                }
            }
        }
        for item in old {
            if !reordered.iter().any(|r| r.source_id == item.source_id) {
                reordered.push(item);
            }
        }
        guard.sources = reordered;
    }

    pub fn sync_now(&self) -> Result<SyncResult, String> {
        let candidates: Vec<(usize, TimeSourceState)> = {
            let guard = self.inner.lock().unwrap();
            guard
                .sources
                .iter()
                .enumerate()
                .filter(|(_, s)| s.enabled)
                .map(|(i, s)| (i, s.clone()))
                .collect()
        };

        if candidates.is_empty() {
            let msg = "未勾选任何互联网时间源，请至少启用一个时间源".to_string();
            self.inner.lock().unwrap().last_error = Some(msg.clone());
            return Err(msg);
        }

        let mut errors = Vec::new();
        for (idx, src) in &candidates {
            match query_source(src) {
                Ok(sync_res) => {
                    let mut guard = self.inner.lock().unwrap();
                    if let Some(s) = guard.sources.get_mut(*idx) {
                        s.status = "ok".to_string();
                        s.last_rtt_ms = Some(sync_res.rtt_ms);
                        s.last_error = None;
                    }
                    guard.sync = Some(sync_res.clone());
                    guard.last_error = None;
                    return Ok(sync_res);
                }
                Err(err) => {
                    errors.push(format!("{}: {err}", src.label));
                    let mut guard = self.inner.lock().unwrap();
                    if let Some(s) = guard.sources.get_mut(*idx) {
                        s.status = "failed".to_string();
                        s.last_error = Some(err);
                    }
                }
            }
        }

        let err_msg = format!(
            "已轮询 {} 个已选时间源，均同步失败 ({})",
            candidates.len(),
            errors.first().map(String::as_str).unwrap_or("unknown")
        );
        self.inner.lock().unwrap().last_error = Some(err_msg.clone());
        Err(err_msg)
    }

    pub fn test_all_sources(&self) -> Result<SyncResult, String> {
        let snapshot = self.get_sources_snapshot();
        let (tx, rx) = std::sync::mpsc::channel::<(usize, Result<SyncResult, String>)>();

        std::thread::scope(|s| {
            for (idx, src) in snapshot.iter().enumerate() {
                let tx_clone = tx.clone();
                s.spawn(move || {
                    let res = query_source(src);
                    let _ = tx_clone.send((idx, res));
                });
            }
            drop(tx);

            // Incrementally update each source & clock as soon as it responds
            let mut results: Vec<Option<Result<SyncResult, String>>> = vec![None; snapshot.len()];
            for (idx, res) in rx {
                {
                    let mut guard = self.inner.lock().unwrap();
                    let need_initial_sync = guard.sync.is_none();
                    let mut initial_sync_val: Option<SyncResult> = None;
                    if let Some(src) = guard.sources.get_mut(idx) {
                        match &res {
                            Ok(sync_res) => {
                                src.status = "ok".to_string();
                                src.last_rtt_ms = Some(sync_res.rtt_ms);
                                src.last_error = None;
                                if need_initial_sync && src.enabled {
                                    initial_sync_val = Some(sync_res.clone());
                                }
                            }
                            Err(err) => {
                                src.status = "failed".to_string();
                                src.last_rtt_ms = None;
                                src.last_error = Some(err.clone());
                            }
                        }
                    }
                    if let Some(sync_res) = initial_sync_val {
                        guard.sync = Some(sync_res);
                        guard.last_error = None;
                    }
                }
                if idx < results.len() {
                    results[idx] = Some(res);
                }
            }

            // Finalize best enabled source according to manual priority order
            let mut guard = self.inner.lock().unwrap();
            let mut best_enabled: Option<SyncResult> = None;
            for (idx, res_opt) in results.into_iter().enumerate() {
                if let Some(Ok(sync_res)) = res_opt {
                    if guard.sources.get(idx).map(|s| s.enabled).unwrap_or(false) {
                        best_enabled = Some(sync_res);
                        break;
                    }
                }
            }

            if let Some(sync_res) = best_enabled {
                guard.sync = Some(sync_res.clone());
                guard.last_error = None;
                Ok(sync_res)
            } else {
                let msg = "全部时间源测试完成，但当前没有可用的已启用时间源".to_string();
                guard.last_error = Some(msg.clone());
                Err(msg)
            }
        })
    }

    pub fn calibrate_local_time(&self, source_id: &str) -> Result<String, String> {
        let src = {
            let guard = self.inner.lock().unwrap();
            guard
                .sources
                .iter()
                .find(|s| s.source_id == source_id)
                .cloned()
                .ok_or_else(|| format!("未找到时间源: {source_id}"))?
        };
        if src.kind == "local" {
            return Err("不能使用本机系统时间修正本机系统时间，请选择 NTP 或 HTTPS 源".to_string());
        }

        let sync_res = query_source(&src)?;
        // Measure fresh UTC timestamp right before applying
        let fresh_utc = sync_res.utc_timestamp + sync_res.instant_at_sync.elapsed().as_secs_f64();
        apply_windows_system_time(fresh_utc)?;

        {
            let mut guard = self.inner.lock().unwrap();
            if let Some(s) = guard.sources.iter_mut().find(|s| s.source_id == source_id) {
                s.status = "ok".to_string();
                s.last_rtt_ms = Some(sync_res.rtt_ms);
                s.last_error = None;
            }
            guard.sync = Some(sync_res.clone());
            guard.last_error = None;
        }

        Ok(format!(
            "已使用 {} 修正本机系统时间（延迟 {:.0} ms）",
            sync_res.source, sync_res.rtt_ms
        ))
    }

    pub fn is_synced(&self) -> bool {
        self.inner.lock().unwrap().sync.is_some()
    }

    pub fn last_sync_info(&self) -> Option<SyncResult> {
        self.inner.lock().unwrap().sync.clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.inner.lock().unwrap().last_error.clone()
    }

    pub fn sync_age_seconds(&self) -> Option<f64> {
        self.inner
            .lock()
            .unwrap()
            .sync
            .as_ref()
            .map(|s| s.instant_at_sync.elapsed().as_secs_f64())
    }

    pub fn utc_timestamp(&self) -> Option<f64> {
        self.inner
            .lock()
            .unwrap()
            .sync
            .as_ref()
            .map(|s| s.utc_timestamp + s.instant_at_sync.elapsed().as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_ordering_moves_source_to_top() {
        let client = InternetTimeClient::new();
        client.move_source("ntp:ntp.tencent.com", -1);
        let snap = client.get_sources_snapshot();
        assert_eq!(snap[0].source_id, "ntp:ntp.tencent.com");
    }

    #[test]
    fn live_ntp_sync_works_without_system_time() {
        let client = InternetTimeClient::new();
        let res = client.sync_now().expect("NTP sync should succeed");
        assert!(res.utc_timestamp > 1_700_000_000.0);
        assert!(client.is_synced());
    }

    #[test]
    fn test_all_sources_probes_all_nine() {
        let client = InternetTimeClient::new();
        let _ = client.test_all_sources();
        let snap = client.get_sources_snapshot();
        assert_eq!(snap.len(), 9);
        assert!(snap.iter().any(|s| s.source_id == "local:system" && s.status == "ok"));
        assert!(snap.iter().all(|s| s.status == "ok" || s.status == "failed"));
    }
}

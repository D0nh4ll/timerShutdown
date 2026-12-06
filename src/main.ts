import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { CONTINENT_POLYGONS, TIMEZONE_CITIES, TimezoneCity } from "./timezones";

interface TimeSourceState {
  source_id: string;
  kind: string;
  target: string;
  label: string;
  enabled: boolean;
  status: "idle" | "ok" | "failed";
  last_rtt_ms: number | null;
  last_error: string | null;
}

interface ActiveTaskState {
  mode: "scheduled" | "countdown";
  target_utc_ts: number;
  total_seconds: number;
  remaining_seconds: number;
  progress: number;
  force_close: boolean;
  dry_run: boolean;
  tz_offset_hours: number;
}

interface BackendState {
  synced: boolean;
  utc_ts: number | null;
  last_error: string | null;
  sync_info: { source: string; rtt_ms: number } | null;
  sources: TimeSourceState[];
  active_task: ActiveTaskState | null;
  shutdown_event: { ok: boolean; message: string; dry_run: boolean } | null;
}

const WEEKDAYS_ZH = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

let theme: "light" | "dark" = "light";
let mode: "scheduled" | "countdown" = "scheduled";
let dayMode: "auto" | "today" | "tomorrow" = "auto";
let currentCity: TimezoneCity = TIMEZONE_CITIES[0];
let hour = 23;
let minute = 0;
let second = 0;
let forceClose = true;
let dryRun = false;
let tzModalOpen = false;
let tzSearch = "";
let snackbar: { text: string; level: "info" | "success" | "warning" | "error" } = {
  text: "正在启动并并行测试全部时间源可用性...",
  level: "info",
};
let initialProbeReported = false;
let backendState: BackendState = {
  synced: false,
  utc_ts: null,
  last_error: null,
  sync_info: null,
  sources: [],
  active_task: null,
  shutdown_event: null,
};

async function callBackend<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>("backend_call", { cmd, args });
}

function formatInternetDateTime(utcTs: number, offsetHours: number) {
  const shiftedMs = (utcTs + offsetHours * 3600) * 1000;
  const d = new Date(shiftedMs);
  const yyyy = d.getUTCFullYear();
  const mm = String(d.getUTCMonth() + 1).padStart(2, "0");
  const dd = String(d.getUTCDate()).padStart(2, "0");
  const hh = String(d.getUTCHours()).padStart(2, "0");
  const mi = String(d.getUTCMinutes()).padStart(2, "0");
  const ss = String(d.getUTCSeconds()).padStart(2, "0");
  const wd = WEEKDAYS_ZH[d.getUTCDay()];
  return { dateStr: `${yyyy}-${mm}-${dd}`, timeStr: `${hh}:${mi}:${ss}`, sec: d.getUTCSeconds(), wd };
}

function formatDuration(secFloat: number): string {
  const total = secFloat > 0 ? Math.ceil(secFloat) : 0;
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function renderDialSvg(sec: number): string {
  const r = 27;
  const c = 2 * Math.PI * r;
  const progress = (sec / 60) * c;
  return `
    <svg width="66" height="66" viewBox="0 0 66 66">
      <circle cx="33" cy="33" r="${r}" fill="none" stroke="var(--md-surface-variant)" stroke-width="5" />
      <circle cx="33" cy="33" r="${r}" fill="none" stroke="var(--md-primary)" stroke-width="5"
        stroke-linecap="round" stroke-dasharray="${progress} ${c}" transform="rotate(-90 33 33)" />
      <text x="33" y="37" text-anchor="middle" font-family="Roboto Mono, monospace"
        font-size="11" font-weight="700" fill="var(--md-on-surface-variant)">${String(sec).padStart(2, "0")}s</text>
    </svg>`;
}

function renderWorldMapSvg(): string {
  const w = 680;
  const h = 205;
  const toXY = (lon: number, lat: number): [number, number] => [
    ((lon + 180) / 360) * w,
    ((90 - lat) / 180) * h,
  ];

  const gridLines: string[] = [];
  for (let lon = -150; lon < 180; lon += 30) {
    const [gx] = toXY(lon, 0);
    gridLines.push(`<line x1="${gx}" y1="0" x2="${gx}" y2="${h}" stroke="var(--md-outline-variant)" stroke-width="1" />`);
  }
  for (const lat of [-60, -30, 0, 30, 60]) {
    const [, gy] = toXY(0, lat);
    gridLines.push(`<line x1="0" y1="${gy}" x2="${w}" y2="${gy}" stroke="var(--md-outline-variant)" stroke-width="1" />`);
  }

  const centerLon = currentCity.offsetHours * 15;
  const [bx1] = toXY(centerLon - 7.5, 0);
  const [bx2] = toXY(centerLon + 7.5, 0);
  const band = `<rect x="${bx1}" y="0" width="${bx2 - bx1}" height="${h}" fill="var(--md-primary)" fill-opacity="0.16" />`;

  const continents = CONTINENT_POLYGONS.map((poly) => {
    const pts = poly.map(([lon, lat]) => toXY(lon, lat).join(",")).join(" ");
    return `<polygon points="${pts}" fill="var(--md-outline)" fill-opacity="0.35" stroke="var(--md-outline)" stroke-width="1" />`;
  }).join("");

  const pins = TIMEZONE_CITIES.map((city) => {
    const [px, py] = toXY(city.lon, city.lat);
    const active = city.id === currentCity.id;
    if (active) {
      const ty = py > 28 ? py - 14 : py + 18;
      const tx = Math.min(Math.max(px, 70), w - 70);
      return `
        <g data-city-id="${city.id}" style="cursor:pointer">
          <circle cx="${px}" cy="${py}" r="11" fill="var(--md-primary)" fill-opacity="0.28" />
          <circle cx="${px}" cy="${py}" r="5.5" fill="var(--md-primary)" stroke="var(--md-on-primary)" stroke-width="1.5" />
          <text x="${tx}" y="${ty}" text-anchor="middle" font-size="10" font-weight="700" fill="var(--md-on-surface)">
            ${city.utcLabel} · ${city.cities.split(" · ")[0]}
          </text>
        </g>`;
    }
    return `
      <circle data-city-id="${city.id}" cx="${px}" cy="${py}" r="4"
        fill="var(--md-on-surface-variant)" stroke="var(--md-surface)" stroke-width="1" style="cursor:pointer" />`;
  }).join("");

  return `<svg class="world-map" viewBox="0 0 ${w} ${h}">${gridLines.join("")}${band}${continents}${pins}</svg>`;
}

function render(): void {
  const root = document.getElementById("app");
  if (!root) return;
  document.documentElement.setAttribute("data-theme", theme);

  const utcTs = backendState.utc_ts;
  const clock = utcTs !== null ? formatInternetDateTime(utcTs, currentCity.offsetHours) : null;
  const firstCity = currentCity.cities.split(" · ")[0];
  const enabledCount = backendState.sources.filter((s) => s.enabled).length;
  const totalCount = backendState.sources.length || 8;

  const badgeHtml = backendState.sync_info
    ? `<div class="pill-badge badge-success">● 当前时间源 · ${backendState.sync_info.source} (${Math.round(backendState.sync_info.rtt_ms)}ms)</div>`
    : `<div class="pill-badge badge-error">● 尚未获取有效时间源</div>`;

  const sourcesHtml = backendState.sources
    .map((s, idx) => {
      const dotColor = !s.enabled
        ? "var(--md-outline)"
        : s.status === "ok"
          ? "var(--md-success)"
          : s.status === "failed"
            ? "var(--md-error)"
            : "var(--md-warning)";
      const meta = !s.enabled
        ? "已禁用"
        : s.status === "ok" && s.last_rtt_ms !== null
          ? `${Math.round(s.last_rtt_ms)}ms`
          : s.status === "failed"
            ? "失效"
            : "待命";
      return `
        <div class="source-item ${s.enabled ? "enabled" : ""} ${s.status === "ok" ? "ok" : ""}" data-toggle-src="${s.source_id}">
          <div class="source-left">
            <span class="source-rank">#${idx + 1}</span>
            <span class="source-dot" style="background:${dotColor}"></span>
            <span class="source-name">${s.label}</span>
          </div>
          <div class="source-controls">
            <span class="source-meta">${meta}</span>
            ${s.kind !== "local" ? `<button class="order-btn" style="width:auto;padding:0 6px;font-weight:700" data-calibrate-src="${s.source_id}" title="使用此源修正本机系统时间">校时</button>` : ""}
            <button class="order-btn" data-move-src="${s.source_id}" data-delta="-1" ${idx === 0 ? "disabled" : ""} title="上移优先级">↑</button>
            <button class="order-btn" data-move-src="${s.source_id}" data-delta="1" ${idx === backendState.sources.length - 1 ? "disabled" : ""} title="下移优先级">↓</button>
          </div>
        </div>`;
    })
    .join("");

  const presets =
    mode === "scheduled"
      ? [
          ["22:30", 22, 30, 0],
          ["23:00", 23, 0, 0],
          ["23:30", 23, 30, 0],
          ["00:00", 0, 0, 0],
          ["01:00", 1, 0, 0],
        ]
      : [
          ["15分钟", 0, 15, 0],
          ["30分钟", 0, 30, 0],
          ["45分钟", 0, 45, 0],
          ["1小时", 1, 0, 0],
          ["2小时", 2, 0, 0],
        ];

  const activeTask = backendState.active_task;
  let statusCardInner = "";
  if (activeTask) {
    const targetFmt = formatInternetDateTime(activeTask.target_utc_ts, currentCity.offsetHours);
    const prefix = activeTask.dry_run ? "[模拟] " : "";
    statusCardInner = `
      <div class="card-kicker">距离关机还剩</div>
      <div class="clock-time" style="font-size:30px;margin-top:4px">${formatDuration(activeTask.remaining_seconds)}</div>
      <div class="progress-track"><div class="progress-fill" style="width:${Math.round(activeTask.progress * 100)}%"></div></div>
      <div class="clock-date">${prefix}预计关机: ${targetFmt.dateStr} ${targetFmt.timeStr} (${currentCity.utcLabel})</div>`;
  } else {
    statusCardInner = `
      <div class="switch-row">
        <span>强制关闭未响应程序 (/f)</span>
        <div class="switch ${forceClose ? "on" : ""}" id="sw-force"><div class="switch-thumb"></div></div>
      </div>
      <div class="switch-row">
        <span>模拟测试模式（到时仅提示，不真关机）</span>
        <div class="switch ${dryRun ? "on" : ""}" id="sw-dry"><div class="switch-thumb"></div></div>
      </div>`;
  }

  let modalHtml = "";
  if (tzModalOpen) {
    const q = tzSearch.trim().toLowerCase();
    const listHtml = TIMEZONE_CITIES.filter((c) =>
      `${c.utcLabel} ${c.cities} ${c.region}`.toLowerCase().includes(q)
    )
      .map((c) => {
        const preview = utcTs !== null ? formatInternetDateTime(utcTs, c.offsetHours).timeStr.slice(0, 5) : "--:--";
        return `
          <div class="tz-row ${c.id === currentCity.id ? "active" : ""}" data-select-city="${c.id}">
            <div>
              <div style="font-size:13px;font-weight:700">${c.utcLabel} &nbsp; ${c.cities}</div>
              <div style="font-size:11px;opacity:0.75">${c.region}</div>
            </div>
            <div style="font-family:'Roboto Mono',monospace;font-weight:700">${preview}</div>
          </div>`;
      })
      .join("");

    modalHtml = `
      <div class="modal-backdrop" id="tz-backdrop">
        <div class="modal-card">
          <div class="card-header" style="margin-bottom:0">
            <span style="font-size:15px;font-weight:700">选择时区与代表城市（世界地图）</span>
            <button class="btn btn-tonal btn-icon" id="tz-close">✕</button>
          </div>
          ${renderWorldMapSvg()}
          <input class="search-input" id="tz-search" placeholder="搜索城市、地区或 UTC 偏移..." value="${tzSearch}" />
          <div class="tz-list">${listHtml}</div>
        </div>
      </div>`;
  }

  root.innerHTML = `
    <div class="app-shell">
      <div class="top-bar" id="drag-bar">
        <div class="brand">
          <div class="brand-badge">⏻</div>
          <div>
            <div class="brand-title">Timer Shutdown · 定时关机</div>
            <div class="brand-sub">Tauri + Material Design 3 · NTP / HTTPS / 本机时间 · 手动排序轮询</div>
          </div>
        </div>
        <div class="top-actions">
          <button class="btn btn-tonal" id="btn-tz">${currentCity.utcLabel} · ${firstCity} ▾</button>
          <button class="btn btn-outlined" id="btn-theme">${theme === "light" ? "深色模式" : "浅色模式"}</button>
          <button class="btn btn-outlined btn-icon" id="btn-min">—</button>
          <button class="btn btn-danger-tonal btn-icon" id="btn-close">✕</button>
        </div>
      </div>

      <div class="columns">
        <div class="col">
          <div class="card">
            <div class="card-header">
              <span class="card-kicker">LIVE INTERNET TIME</span>
              <button class="btn btn-tonal" id="btn-sync">立即同步</button>
            </div>
            <div class="clock-hero">
              ${renderDialSvg(clock ? clock.sec : 0)}
              <div>
                <div class="clock-time">${clock ? clock.timeStr : "--:--:--"}</div>
                <div class="clock-date">${clock ? `${clock.dateStr} ${clock.wd} · ${currentCity.utcLabel} (${firstCity})` : "正在连接互联网时间服务器..."}</div>
              </div>
            </div>
            ${badgeHtml}
          </div>

          <div class="card card-grow">
            <div class="card-header">
              <span style="font-size:13px;font-weight:700">时间源多选与手动排序轮询</span>
              <div style="display:flex;align-items:center;gap:6px">
                <button class="btn btn-tonal" id="btn-test-all" style="padding:4px 10px;font-size:11px">测试全部</button>
                <span class="pill-badge badge-tertiary">${enabledCount}/${totalCount} 已启用</span>
              </div>
            </div>
            <div class="sources-list">${sourcesHtml}</div>
            <div style="font-size:11px;color:var(--md-on-surface-variant);margin-top:6px">
              按 #1→#${totalCount} 手动优先级轮询；当前源失效时自动切换下一已选源
            </div>
          </div>
        </div>

        <div class="col">
          <div class="card">
            <div class="segmented">
              <button class="seg-btn ${mode === "scheduled" ? "active" : ""}" data-mode="scheduled">${mode === "scheduled" ? "✓ " : ""}定时关机</button>
              <button class="seg-btn ${mode === "countdown" ? "active" : ""}" data-mode="countdown">${mode === "countdown" ? "✓ " : ""}倒计时关机</button>
            </div>

            ${
              mode === "scheduled"
                ? `<div class="chips-row" style="margin-bottom:4px">
                    ${(["auto", "today", "tomorrow"] as const)
                      .map(
                        (k) =>
                          `<button class="chip ${dayMode === k ? "active" : ""}" data-day="${k}">${k === "auto" ? "自动顺延" : k === "today" ? "今天" : "明天"}</button>`
                      )
                      .join("")}
                  </div>`
                : ""
            }

            <div class="steppers-row">
              <div class="stepper">
                <button class="stepper-btn" data-step="h" data-d="1">▲</button>
                <input class="stepper-input" id="in-h" maxlength="2" value="${String(hour).padStart(2, "0")}" />
                <button class="stepper-btn" data-step="h" data-d="-1">▼</button>
                <span class="stepper-label">时</span>
              </div>
              <span class="colon">:</span>
              <div class="stepper">
                <button class="stepper-btn" data-step="m" data-d="1">▲</button>
                <input class="stepper-input" id="in-m" maxlength="2" value="${String(minute).padStart(2, "0")}" />
                <button class="stepper-btn" data-step="m" data-d="-1">▼</button>
                <span class="stepper-label">分</span>
              </div>
              <span class="colon">:</span>
              <div class="stepper">
                <button class="stepper-btn" data-step="s" data-d="1">▲</button>
                <input class="stepper-input" id="in-s" maxlength="2" value="${String(second).padStart(2, "0")}" />
                <button class="stepper-btn" data-step="s" data-d="-1">▼</button>
                <span class="stepper-label">秒</span>
              </div>
            </div>

            <div class="chips-row">
              ${presets
                .map(
                  ([lbl, h, m, s]) =>
                    `<button class="chip" data-preset="${h},${m},${s}">${lbl}</button>`
                )
                .join("")}
            </div>
          </div>

          <div class="card">${statusCardInner}</div>

          <button class="btn ${activeTask ? "btn-danger-tonal" : "btn-filled"}" id="btn-action" style="width:100%">
            ${activeTask ? "取消关机任务" : mode === "scheduled" ? "开始定时关机" : "开始倒计时关机"}
          </button>

          <div class="snackbar ${snackbar.level}">${snackbar.text}</div>
        </div>
      </div>
    </div>
    ${modalHtml}`;

  bindEvents();
}

function bindEvents(): void {
  const dragBar = document.getElementById("drag-bar");
  dragBar?.addEventListener("mousedown", (e) => {
    if ((e.target as HTMLElement).closest("button")) return;
    getCurrentWindow().startDragging().catch(() => {});
  });

  document.getElementById("btn-min")?.addEventListener("click", () => getCurrentWindow().minimize().catch(() => {}));
  document.getElementById("btn-close")?.addEventListener("click", () => getCurrentWindow().close().catch(() => {}));
  document.getElementById("btn-theme")?.addEventListener("click", () => {
    theme = theme === "light" ? "dark" : "light";
    render();
  });

  document.getElementById("btn-tz")?.addEventListener("click", () => {
    tzModalOpen = true;
    render();
  });

  document.getElementById("btn-sync")?.addEventListener("click", async () => {
    snackbar = { text: "正在按手动优先级轮询时间源...", level: "info" };
    render();
    try {
      backendState = await callBackend<BackendState>("sync_now");
      if (backendState.sync_info) {
        snackbar = {
          text: `同步成功：${backendState.sync_info.source} (${Math.round(backendState.sync_info.rtt_ms)}ms)`,
          level: "success",
        };
      }
    } catch (err) {
      snackbar = { text: `同步失败：${String(err)}`, level: "error" };
    }
    render();
  });

  document.getElementById("btn-test-all")?.addEventListener("click", async () => {
    snackbar = { text: "正在并行测试全部时间源可用性...", level: "info" };
    render();
    try {
      backendState = await callBackend<BackendState>("test_all_sources");
      const okCount = backendState.sources.filter((s) => s.status === "ok").length;
      snackbar = {
        text: `全部时间源测试完成：${okCount}/${backendState.sources.length} 可用`,
        level: okCount > 0 ? "success" : "error",
      };
    } catch (err) {
      snackbar = { text: `测试失败：${String(err)}`, level: "error" };
    }
    render();
  });

  document.querySelectorAll<HTMLElement>("[data-calibrate-src]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const sourceId = btn.dataset.calibrateSrc!;
      snackbar = { text: "正在获取该源时间并修正本机系统时间...", level: "info" };
      render();
      try {
        const res = await callBackend<{ state: BackendState; message: string }>(
          "calibrate_local_time",
          { source_id: sourceId }
        );
        backendState = res.state;
        snackbar = { text: res.message, level: "success" };
      } catch (err) {
        snackbar = { text: String(err), level: "error" };
      }
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-move-src]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const sourceId = btn.dataset.moveSrc!;
      const delta = Number(btn.dataset.delta!);
      backendState = await callBackend<BackendState>("move_source", { source_id: sourceId, delta });
      snackbar = { text: "已更新 NTP/HTTPS 时间源手动轮询顺序", level: "info" };
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-toggle-src]").forEach((el) => {
    el.addEventListener("click", async () => {
      const sourceId = el.dataset.toggleSrc!;
      const cur = backendState.sources.find((s) => s.source_id === sourceId);
      if (!cur) return;
      backendState = await callBackend<BackendState>("toggle_source", {
        source_id: sourceId,
        enabled: !cur.enabled,
      });
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (backendState.active_task) {
        snackbar = { text: "请先取消当前关机任务后再切换模式", level: "warning" };
        render();
        return;
      }
      mode = btn.dataset.mode as "scheduled" | "countdown";
      if (mode === "scheduled") {
        hour = 23;
        minute = 0;
        second = 0;
      } else {
        hour = 0;
        minute = 30;
        second = 0;
      }
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-day]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dayMode = btn.dataset.day as "auto" | "today" | "tomorrow";
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-step]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const k = btn.dataset.step!;
      const d = Number(btn.dataset.d!);
      if (k === "h") hour = (hour + d + 24) % 24;
      if (k === "m") minute = (minute + d + 60) % 60;
      if (k === "s") second = (second + d + 60) % 60;
      render();
    });
  });

  const bindInput = (id: string, max: number, setter: (v: number) => void) => {
    const inp = document.getElementById(id) as HTMLInputElement | null;
    inp?.addEventListener("change", () => {
      const v = Math.max(0, Math.min(max, Number(inp.value) || 0));
      setter(v);
      render();
    });
  };
  bindInput("in-h", 23, (v) => (hour = v));
  bindInput("in-m", 59, (v) => (minute = v));
  bindInput("in-s", 59, (v) => (second = v));

  document.querySelectorAll<HTMLElement>("[data-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const [h, m, s] = btn.dataset.preset!.split(",").map(Number);
      hour = h;
      minute = m;
      second = s;
      render();
    });
  });

  document.getElementById("sw-force")?.addEventListener("click", () => {
    forceClose = !forceClose;
    render();
  });
  document.getElementById("sw-dry")?.addEventListener("click", () => {
    dryRun = !dryRun;
    render();
  });

  document.getElementById("btn-action")?.addEventListener("click", async () => {
    try {
      if (backendState.active_task) {
        backendState = await callBackend<BackendState>("cancel_task");
        snackbar = { text: "已取消定时关机任务", level: "info" };
      } else {
        backendState = await callBackend<BackendState>("start_task", {
          mode,
          hour,
          minute,
          second,
          day_mode: dayMode,
          force_close: forceClose,
          dry_run: dryRun,
          tz_offset_hours: currentCity.offsetHours,
        });
        snackbar = { text: "关机任务已启动（严格按互联网时间计时）", level: "success" };
      }
    } catch (err) {
      snackbar = { text: String(err), level: "error" };
    }
    render();
  });

  if (tzModalOpen) {
    document.getElementById("tz-close")?.addEventListener("click", () => {
      tzModalOpen = false;
      render();
    });
    document.getElementById("tz-backdrop")?.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).id === "tz-backdrop") {
        tzModalOpen = false;
        render();
      }
    });
    const searchEl = document.getElementById("tz-search") as HTMLInputElement | null;
    searchEl?.focus();
    searchEl?.setSelectionRange(tzSearch.length, tzSearch.length);
    searchEl?.addEventListener("input", () => {
      tzSearch = searchEl.value;
      render();
    });
    document.querySelectorAll<HTMLElement>("[data-select-city], [data-city-id]").forEach((el) => {
      el.addEventListener("click", () => {
        const id = el.dataset.selectCity || el.dataset.cityId;
        const found = TIMEZONE_CITIES.find((c) => c.id === id);
        if (found) {
          currentCity = found;
          tzModalOpen = false;
          snackbar = { text: `已切换时区：${found.utcLabel}（${found.cities}）`, level: "info" };
          render();
        }
      });
    });
  }
}

async function pollState(): Promise<void> {
  try {
    backendState = await callBackend<BackendState>("get_state");
    if (!initialProbeReported && backendState.sources.length > 0 && backendState.sources.every((s) => s.status !== "idle")) {
      initialProbeReported = true;
      const okCount = backendState.sources.filter((s) => s.status === "ok").length;
      snackbar = {
        text: `启动测速完成：${okCount}/${backendState.sources.length} 个时间源可用`,
        level: okCount > 0 ? "success" : "error",
      };
    }
    if (backendState.shutdown_event) {
      snackbar = {
        text: backendState.shutdown_event.message,
        level: backendState.shutdown_event.ok ? "success" : "error",
      };
    }
    render();
  } catch {
    // Ignore transient poll errors while sidecar initializes
  }
}

render();
void pollState();
setInterval(() => void pollState(), 300);

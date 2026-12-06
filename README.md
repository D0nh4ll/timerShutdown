# TimerShutdown · 互联网定时关机

基于 **Tauri v2 + TypeScript + Vite + Rust** 构建的 Windows 桌面定时关机工具，采用 Material Design 3 风格无边框界面，支持通过互联网时间（NTP / HTTPS）精准校准后执行定时或倒计时关机。

## 功能特性

- **多源互联网时间同步**
  - **NTP 时间源**：阿里云 NTP (`ntp.aliyun.com`)、腾讯云 NTP (`ntp.tencent.com`)、微软 NTP (`time.windows.com`)、Cloudflare NTP (`time.cloudflare.com`)、NTP Pool (`pool.ntp.org`)
  - **HTTPS 时间源**：百度、Cloudflare、微软（自动读取 Windows 系统代理设置）
  - **本地兜底**：支持本机系统时间，并在后台定期检测延迟（RTT）与校准状态
- **两种定时关机模式**
  - **定点关机**：支持时区切换与目标时刻设定（支持「自动顺延 / 今天 / 明天」策略）
  - **倒计时关机**：按指定时长倒计时触发关机
- **关机控制与安全测试**
  - 支持「强制关闭应用程序」（对应 `shutdown /s /t 0 /f`）
  - 支持「模拟运行（Dry Run）」模式，到达目标时间仅提示而不实际关机
  - 支持随时取消定时任务

## 项目结构

```text
timer/
├── index.html                  # 前端入口页面
├── package.json                # 前端依赖与构建脚本
├── tsconfig.json               # TypeScript 配置
├── vite.config.ts              # Vite 构建配置
├── app.ico                     # 应用图标
├── public/fonts/               # Roboto / RobotoMono 本地字体
├── src/                        # 前端源码
│   ├── main.ts                 # UI 交互与状态渲染
│   ├── styles.css              # Material Design 3 样式
│   └── timezones.ts            # 时区列表配置
└── src-tauri/                  # Tauri Rust 后端
    ├── Cargo.toml              # Rust 依赖 (tauri, chrono, ureq, serde)
    ├── tauri.conf.json         # Tauri 窗口与打包配置
    ├── build.rs                # Tauri 构建脚本
    ├── capabilities/           # Tauri v2 权限配置
    └── src/
        ├── main.rs             # 程序入口
        ├── lib.rs              # 后台同步循环与前后端指令调度
        ├── net_time.rs         # NTP / HTTPS 互联网时间同步实现
        └── shutdown_ctrl.rs    # 定时计算与 Windows 关机控制
```

## 下载使用

前往仓库的 [Releases](https://github.com/D0nh4ll/timerShutdown/releases) 页面下载最新的 `TimerShutdown.exe` 即可直接运行（Windows 平台）。

## 本地开发与构建

### 环境要求
- [Node.js](https://nodejs.org/) (18+)
- [Rust](https://www.rust-lang.org/) 工具链
- Windows WebView2（Windows 10/11 通常已预装）

### 安装与运行

```bash
# 安装前端依赖
npm install

# 启动 Tauri 开发模式
npx tauri dev

# 仅构建前端静态资源 (输出到 dist-web/)
npm run build

# 构建 Windows 可执行文件
npm run build:exe
```

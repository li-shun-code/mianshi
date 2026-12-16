# DevNote Studio（纯客户端 · Tauri v2）

面向研发工程师的本地 AI 工作台与技术文档工作空间，基于 **Tauri v2 (Rust) + Vue 3 + TypeScript + Tailwind CSS + Element Plus** 构建，原生支持 **macOS (Apple Silicon / Intel)** 与 **Windows (x64)**，所有数据与会话均保存在本地应用目录，零外部数据库依赖。

> 当前 `main` 分支为纯桌面客户端版本；原 Spring Boot + Docker 服务端版本已完整备份在 `server-springboot` 分支。

## 核心架构与特性

- **统一 `ai_core` 引擎驱动**：应用内所有对话、工作区工具调用、记忆提取与扩展能力均由 Rust 侧统一的 `ai_core` 模块驱动（`ai_engine.rs` + `ai_core/`），支持：
  - **云端 / 本地 OpenAI 兼容 API**：支持 DeepSeek、OpenAI、通义千问、硅基流动、Ollama 等兼容接口；API Key 使用 **AES-256-GCM** 加密存储于内置 SQLite。
  - **本地 AI CLI 直连**：支持 **Claude Code (`claude`)**、**OpenAI Codex CLI (`codex`)**、**Pi Coding Agent (`pi`)** 与自定义本地 CLI；内置一键自动探测、流式事件解析与 **空闲超时（Idle Timeout）** 保护（按两次有效输出间隔计时并设总上限，默认 300 秒、最高 1800 秒，避免长任务误触发超时；Windows 自动隐藏控制台窗口）。
- **Codex Desktop 风格工作区**：
  - 极简蓝白桌面布局，统一对话体验（无繁琐模式切换与回复折叠），按需通过 **权限等级**（Plan 只读 / 询问 / 自动编辑 / 完全自主）与实时审批卡片控制本地文件读写与命令执行。
  - **会话命名空间隔离（Session Isolation）**：每个通用会话与项目会话均拥有独立的 `namespace:sessionId` 键，流式输出、工具活动时间线、取消信号与冻结记忆快照严格隔离，切换项目或会话不会串台。
  - 支持 Mermaid 流程图（缩放后可平滑拖动与滚动，Ctrl/Cmd + 滚轮缩放不劫持常规滚动）、Markmap 思维导图、项目文档树、本地 Git Diff 抽屉、内置浏览器抽屉与扩展插件中心。
- **轻量 IM 桥接（微信 / QQ）**：
  - 企业微信支持单步 Webhook URL 粘贴接入；
  - QQ 支持「QQ 官方 Bot（一行 `AppID:AppSecret` 自动拆分）」与「NapCat / OneBot 本地一键预设」，高级协议字段默认折叠收纳。

## 本地开发与构建

### 前置依赖

- **Node.js 18+**
- **Rust 工具链（`rustup` / `cargo`）**：macOS / Linux 通过官方 `rustup` 安装；Windows 需安装 `rustup` 与 Visual Studio C++ Build Tools（含 WebView2）。

### 开发与测试

```bash
npm install
npm run tauri dev
```

前端构建与回归测试：

```bash
npm run build
node --test tests/*.test.mjs
cd src-tauri && cargo test
```

### 打包安装包（macOS & Windows）

- **macOS (`.app` / `.dmg`)**：
  ```bash
  ./scripts/build-mac.sh
  ./scripts/build-mac.sh --universal
  ```
- **Windows (`.exe` NSIS / `.msi`)**：
  ```powershell
  .\scripts\build-win.ps1
  ```
- **GitHub Actions 云端双平台构建**：推送 `v*` 标签或手动触发 `Build & Release Desktop App (macOS & Windows)` 工作流即可产出 macOS Universal 与 Windows x64 安装包。

## 本地 AI CLI 说明

在左侧进入 **「AI 引擎配置」**，点击 **「自动探测本机 CLI」** 即可识别已安装工具并一键填入：

| 引擎 | 默认命令 | 说明 |
| --- | --- | --- |
| Claude Code | `claude` | 通过 `--output-format stream-json --verbose` 流式调用，读写模式下自动附带 `--permission-mode acceptEdits`，需先完成 `claude` 登录 |
| Codex CLI | `codex` | 通过 `codex exec -` 标准输入流式调用，需先完成 Codex 登录或环境变量配置 |
| Pi Agent | `pi` | 通过 `pi -p` 调用本地 Pi Coding Agent |
| 自定义 CLI | 任意可执行路径 | 支持 `{prompt}` 占位符或通过 stdin 传入提示词 |

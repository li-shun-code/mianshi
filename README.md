# 智面 AI 桌面版（纯客户端 · Tauri v2）

全本地运行的 AI 模拟面试、知识库 RAG 检索与简历工坊桌面应用。无需 Java 后端或 Docker 容器，开箱即用，原生支持 **macOS (Apple Silicon / Intel)** 与 **Windows (x64)**。

> 当前 `main` 分支为纯桌面客户端版本；原 Spring Boot + Docker 服务端版本已完整备份在 `server-springboot` 分支。

## 核心特性

- **纯客户端本地架构**：Tauri v2 (Rust) + 内置 SQLite（WAL 模式 + FTS5 中文分词全文检索），所有数据保存在本地应用目录，零外部数据库依赖。
- **多引擎 AI 接入**：
  - **自定义云端/本地 API（OpenAI 兼容）**：支持 DeepSeek、OpenAI、通义千问、硅基流动、Ollama 等任意兼容接口；API Key 使用 **AES-256-GCM** 加密存储于 SQLite，主密钥自动持久化在系统 AppData 目录。
  - **本地 AI CLI 直连**：内置一键自动探测与连通性测试，支持 **Claude Code (`claude`)**、**OpenAI Codex CLI (`codex`)**、**Pi Coding Agent (`pi`)** 以及 **自定义本地 CLI 命令**（Windows 下自动静默隐藏控制台窗口并兼容 `.cmd`/`.bat`）。
- **蓝白极简专业 UI**：基于 Vue 3 + Element Plus + Tailwind CSS，全站统一清爽蓝白配色，全部交互使用框架弹窗与提示组件，无浏览器原生弹窗。
- **完整面试与简历工作流**：
  - 6 阶段 AI 模拟面试状态机（自我介绍 → 项目深挖 → 技术基础 → 系统设计 → 反问 → 自动生成评分复盘报告）与实时流式输出。
  - 专属知识库：支持单文件/ZIP 批量导入、多级目录树与 SQLite FTS5 BM25 检索，面试时自动召回引用。
  - 简历工坊：4 套精致 A4 简历模板（极简蓝白、经典双栏、技术开发者、传统清爽），支持 AI STAR 优化、JD 诊断、版本快照与无损回滚。

## 本地开发与启动

### 前置依赖

- **Node.js 18+**
- **Rust 工具链 (`rustup` / `cargo`)**：
  - macOS / Linux：`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
  - Windows：安装 [rustup](https://rustup.rs) 及 Visual Studio C++ Build Tools（含 WebView2，Windows 10/11 默认自带）

### 开发模式运行

```bash
npm install
npm run tauri dev
```

### 一键打包安装包（macOS & Windows）

- **macOS (`.app` / `.dmg`)**：
  ```bash
  # 本机架构打包
  ./scripts/build-mac.sh

  # Universal 通用包（同时兼容 Apple Silicon M 系列与 Intel Mac）
  ./scripts/build-mac.sh --universal
  ```
- **Windows (`.exe` NSIS / `.msi`)**：
  ```powershell
  # PowerShell
  .\scripts\build-win.ps1

  # 或 CMD / 双击运行
  scripts\build-win.bat
  ```
- **GitHub Actions 云端双平台一键构建（在 Mac 上也能直接产出 Windows 安装包）**：
  - 推送 `v*` 标签自动创建正式 Release，或在 GitHub Actions 页面手动触发 `Build & Release Desktop App (macOS & Windows)`，即可同时下载 **macOS Universal (`.dmg`)** 与 **Windows x64 (`.exe` / `.msi`)** 安装包。

## 本地 AI CLI 配置说明

在应用左侧进入 **「AI 引擎配置」**，点击 **「自动探测本机 CLI」** 即可识别已安装的工具并一键填入配置：

| 引擎 | 默认命令 | 说明 |
| --- | --- | --- |
| Claude Code | `claude` | 通过 `claude -p --output-format text` 非交互调用，需先完成 `claude` 登录 |
| Codex CLI | `codex` | 通过 `codex exec -` 标准输入调用，需先完成 Codex 登录或配置环境 |
| Pi Agent | `pi` | 通过 `pi -p` 调用本地 Pi Coding Agent |
| 自定义 CLI | 任意可执行路径 | 支持 `{prompt}` 占位符或通过 stdin 传入提示词 |

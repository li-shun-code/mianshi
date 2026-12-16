# DevNote Studio Glossary

Personal technical workspace for organizing software projects, unified AI coding/documentation workflows, architecture diagrams, and reusable engineering knowledge.

## Core Concepts

**Project**:
A top-level unit representing a software system or work initiative, containing a **Project Archive**, a tree of **Directories** and **Documents**, dedicated project chat sessions, and optional links to local source code paths.
_Avoid_: Repo, workspace (when referring to a single project).

**Project Archive**:
Structured metadata for a **Project** (role, period, tech stack, summary, and highlights) used as the source when syncing into career assets or knowledge summaries.

**AI Core (`ai_core`)**:
The single unified Rust AI execution layer (`ai_engine.rs` + `ai_core/`) that drives all chat completions, streaming, workspace tool execution, memory recall, and plugin capabilities across both OpenAI-compatible APIs and local CLIs (`claude`, `codex`, `pi`, custom CLI).

**空闲超时 (Idle Timeout)**:
Per-read inactivity timeout used when streaming from local AI CLIs. Instead of aborting long-running tasks at a fixed wall-clock limit, the timer resets whenever new stdout/stderr chunks arrive, bounded by a generous total safety ceiling (15–60 minutes).

**会话命名空间隔离 (Session Isolation)**:
Strict scoping of chat messages, streaming delta/activity events, cancellation keys (`project-chat:{namespace}:{sessionId}`), frozen memory snapshots, and prompt caches to a unique `{namespace}:{sessionId}` key so switching projects or sessions never leaks state across threads.

**Permission Mode**:
Four-tier workspace execution control (**Plan** read-only, **Ask** interactive approval, **Accept Edits** automatic file edits, **Full Auto** autonomous execution) governing whether `ai_core` may write local files or run shell commands inside linked project directories.

**IM Bridge**:
Lightweight local integration panel for forwarding or receiving assistant messages via WeCom (single-step webhook) or QQ (QQ Official Bot `AppID:AppSecret` / NapCat OneBot local preset).

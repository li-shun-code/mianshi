# ADR 0002: In-App Project Documentation Store & Mode-Scoped Local Source Boundaries

Status: Updated (2026-12-17)

AI-generated **Directories** and **Documents** are persisted inside **ls-agent**'s in-app project store rather than written as untracked `.md` files into linked source repositories. At the same time, Work mode now supports controlled local code edits, single-repo task binding, and read-only Git Review.

## Decision

1. **In-App Docs Remain Isolated from Git Working Trees**: Project notes and architecture documents stay in the app store (with on-demand Markdown export and Knowledge Base sync), while the backend materializes a temporary read-only doc mirror per turn so CLI and API engines can inspect existing docs without polluting `git status`.
2. **Mode-Scoped Source Code Access**:
   - **Chat / Study / Plan modes**: Linked source directories remain strictly read-only (`list_dir`, `find_files`, `read_file`, `search_code`, `git_log`).
   - **Work mode (`ask` / `accept_edits` / `bypass`)**: Authorized project directories allow gated edits (`patch_file`, `write_file`) and sandboxed command/test execution (`run_workspace_command`, `project_check.rs`), guarded by per-turn Git checkpoints, hardline command blocking, and sensitive-file filters (`.env*`, `*.key`, `*.pem`, etc.).
3. **Single-Repo Task Binding & Snapshot-Ticket Git Review**:
   - `TaskRepo` (`src-tauri/src/commands/project_targets.rs`) binds desktop coding turns to a verified single Git repository root (re-checking HEAD and metadata fingerprints before dispatch and after approval, rejecting symlinks/worktrees/packed-refs mismatches).
   - `GitReview` (`src-tauri/src/commands/git_review.rs` + `src/components/GitReview.vue`) provides read-only diff review backed by server-side HEAD-pinned snapshot tickets (`ReviewRegistry`) without mutating `.git/index` or executing repo filters/hooks.

## Consequences

- Personal notes never pollute work repositories, while Work mode delivers real, auditable coding and verification loops.
- Stale branches, swapped directories, or symlink escapes fail closed before any diff preview or test preset executes.

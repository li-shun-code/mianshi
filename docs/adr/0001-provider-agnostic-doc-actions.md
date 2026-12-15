# Provider-Agnostic Workspace Action Protocol with Atomic Change Batches

Project AI assistants in DevNote Studio must run identically across both OpenAI-compatible HTTP APIs and local coding CLIs (Claude Code, Codex, Pi, custom CLI), which do not share a uniform native function-calling wire protocol. We therefore emit structured `<workspace_actions>` JSON blocks inside assistant responses, parse and fold them in the frontend during streaming, and execute each turn's directory/document mutations automatically as an atomic **Change Batch** with one-click full revert.

## Considered Options

- **OpenAI native function calling / MCP tools**: cleaner for HTTP APIs, but incompatible with arbitrary local CLI providers and requires extra server plumbing.
- **Manual per-message "Apply" buttons**: safe, but forces the user to click repeatedly when organizing multi-directory project documentation.

## Consequences

- Every AI provider (API or CLI) can directly create nested directories, create/update/append documents, and move/rename nodes without extra provider-specific adapters.
- Destructive deletions are excluded from automated AI actions; overwrites always capture a **Snapshot** and are reversible via the turn's **Change Batch**.

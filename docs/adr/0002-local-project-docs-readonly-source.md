# In-App Project Documentation Store with Read-Only Source Code & Doc Mirror

AI-generated **Directories** and **Documents** are persisted strictly inside DevNote Studio's in-app project store rather than written as `.md` files into the user's linked local source code repository. Keeping the linked codebase strictly read-only prevents polluting `git status` in company or personal repositories while still allowing manual Markdown export on demand. To let local CLI agents proactively search and read existing project documentation without exceeding prompt limits, the backend materializes an isolated, temporary read-only mirror of the project's documents per turn and exposes keyword-matched excerpts to HTTP API providers.

## Considered Options

- **Write `.md` files directly into the linked source repository**: simple for CLI tools, but risks dirtying work repositories or leaking personal notes into version control.
- **Inject all project documents verbatim into every prompt**: fails to scale beyond a handful of documents and rapidly exhausts context budgets.

## Consequences

- Source repositories remain untouched; users explicitly opt in via Export Markdown when they want files on disk.
- Both CLI and API engines can inspect existing documentation before deciding whether to update an existing **Document** or create a new one.

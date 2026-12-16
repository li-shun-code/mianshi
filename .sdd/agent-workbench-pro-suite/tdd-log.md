# TDD Log — agent-workbench-pro-suite

## Wave 1 Red Phase (T-001, T-002, T-003)
- **Command**: `node --test tests/sdd-workbench-pro-backend.test.mjs tests/sdd-workbench-pro-stores.test.mjs tests/sdd-workbench-pro-schema.test.mjs`
- **Result**: `8 tests, 0 pass, 8 fail` (100% behavioral Red)
- **AC Mapping**:
  - `T-001` (`AC-1`, `AC-2`, `AC-3`, `AC-4`): `tests/sdd-workbench-pro-backend.test.mjs` — failed on missing `pub mod project_rules;`, missing `project_rules.rs`, and missing `WorkspacePromptParams` fields (`project_rules_text`, `active_plan_context`, `sdd_phase_hint`).
  - `T-002` (`AC-1`, `AC-2`, `AC-3`, `AC-5`): `tests/sdd-workbench-pro-stores.test.mjs` — failed on missing `planModeStore.ts`, `tokenBudgetStore.ts`, `sddWorkflowStore.ts`.
  - `T-003` (`AC-2`, `AC-3`, `AC-5`, `AC-6`, `AC-8`): `tests/sdd-workbench-pro-schema.test.mjs` — failed on missing `checkpointRef`/`activePlan`/`tokenUsage` persistence, missing `postEditHookEnabled`/`postEditHookCommand`, and missing `/sdd` & `/bugfix` slash commands.

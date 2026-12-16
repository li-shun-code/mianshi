import type { ProjectCheckResult } from '../api/tauri';

export type TestTarget = { root: string; primary: boolean; revision: string };
export type TargetList = { targets: TestTarget[]; limited: boolean; skipped: number };
export type LocalCheckEntry = ProjectCheckResult & {
  command: string;
  at: string;
  root?: string;
  preset?: string;
  outputExpired?: boolean;
};
export type TestSummary = Pick<LocalCheckEntry, 'status' | 'exitCode' | 'at' | 'command'>;
export const testManifests: Readonly<Record<string, string>> = {
  'maven-test': 'pom.xml', 'npm-test': 'package.json', 'cargo-test': 'Cargo.toml',
};

// A shared parent, even one with just one eligible child, never preselects that child.
export function initialTestRoot(targets: TestTarget[]) {
  return targets.length === 1 && targets[0].primary ? targets[0].root : '';
}

// History is not a claim that the currently visible files were tested.
// Key by canonical root, not repo basename; never send process output to review.
export function lastTests(rows: LocalCheckEntry[]) {
  const items = new Map<string, TestSummary>();
  for (const row of rows) {
    if (!row.root || !row.runId || items.has(row.root) ||
        !Object.prototype.hasOwnProperty.call(testManifests, row.preset || '')) continue;
    items.set(row.root, { status: row.status, at: row.at, exitCode: row.exitCode, command: row.command });
  }
  return items;
}

export function historySummary(row: LocalCheckEntry): LocalCheckEntry {
  if (!row.preset?.endsWith('-test')) return row;
  return { ...row, stdout: '', stderr: '', outputExpired: true };
}

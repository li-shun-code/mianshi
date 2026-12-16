import fs from 'node:fs';
import path from 'node:path';

function readDirFiles(dirPath, ext) {
  if (!fs.existsSync(dirPath)) return '';
  return fs
    .readdirSync(dirPath)
    .filter((f) => f.endsWith(ext))
    .sort()
    .map((f) => fs.readFileSync(path.join(dirPath, f), 'utf8'))
    .join('\n');
}

/**
 * Reads a source file and, when the file has been modularized into companion submodules
 * (e.g. commands.rs -> commands/*.rs, SshManagerModal.vue -> ssh/*.vue), concatenates its
 * companion submodule sources so legacy static-path assertions retain 100% assertion strength.
 */
export function readSourceWithSubmodules(rootDir, relPath) {
  const normalized = relPath.replace(/\\/g, '/');
  const abs = path.isAbsolute(normalized) ? normalized : path.join(rootDir, normalized);
  const base = fs.readFileSync(abs, 'utf8');

  if (normalized.endsWith('src-tauri/src/commands.rs')) {
    return base + '\n' + readDirFiles(path.join(path.dirname(abs), 'commands'), '.rs');
  }
  if (normalized.endsWith('src-tauri/src/ai_engine.rs')) {
    return base + '\n' + readDirFiles(path.join(path.dirname(abs), 'ai_core'), '.rs');
  }
  if (normalized.endsWith('src/components/SshManagerModal.vue')) {
    return base + '\n' + readDirFiles(path.join(path.dirname(abs), 'ssh'), '.vue');
  }
  if (normalized.endsWith('src/views/ResumeView.vue')) {
    return base + '\n' + readDirFiles(path.join(path.dirname(abs), '../components/resume'), '.vue');
  }
  if (normalized.endsWith('src/views/AssistantWorkspaceView.vue')) {
    const wsDir = readDirFiles(path.join(path.dirname(abs), '../components/workspace'), '.vue');
    const compFile = path.join(path.dirname(abs), '../composables/useWorkspaceAgentFeatures.ts');
    const compText = fs.existsSync(compFile) ? fs.readFileSync(compFile, 'utf8') : '';
    return base + '\n' + wsDir + '\n' + compText;
  }
  return base;
}

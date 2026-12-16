#!/usr/bin/env node
/**
 * sdd-gate.js — Deterministic SDD+TDD Gate, Anti-Bluff Scanner & Living Spec Merger.
 * Zero external dependencies (Node.js >= 18 CommonJS, works in any repo).
 *
 * Commands:
 *   node sdd-gate.js status [projectRoot]
 *   node sdd-gate.js check-gate <PLAN_DRAFTING|TDD_RED|TDD_GREEN|VERIFY_DONE|DONE> [projectRoot]
 *   node sdd-gate.js anti-bluff [projectRoot] [--max-java-lines=400] [--ban-regex=...]
 *   node sdd-gate.js merge-spec <feature> [domain] [projectRoot]
 */
const fs = require('node:fs')
const path = require('node:path')

const [, , cmd, ...args] = process.argv

function fail(msg) {
  console.error(`[SDD-GATE FAIL] ${msg}`)
  process.exit(1)
}

function readJsonSafe(filePath) {
  if (!fs.existsSync(filePath)) return null
  return JSON.parse(fs.readFileSync(filePath, 'utf-8'))
}

function parseTasks(tasksPath) {
  if (!fs.existsSync(tasksPath)) return { total: 0, done: 0, unchecked: [], parallelConflicts: [] }
  const text = fs.readFileSync(tasksPath, 'utf-8')
  const lines = text.split('\n')
  const unchecked = []
  let total = 0
  let done = 0
  let currentWave = 'default'
  const waveParallelFiles = new Map()
  let curTask = null

  for (const line of lines) {
    const waveMatch = line.match(/^##\s+(Wave\s+\S+.*)/i)
    if (waveMatch) {
      currentWave = waveMatch[1].trim()
      if (!waveParallelFiles.has(currentWave)) waveParallelFiles.set(currentWave, [])
      curTask = null
      continue
    }
    const taskMatch = line.match(/^\s*-\s+\[([ xX])\]\s+(T-\d+)/)
    if (taskMatch) {
      total++
      const isDone = taskMatch[1].toLowerCase() === 'x'
      if (isDone) done++
      else unchecked.push(taskMatch[2])
      curTask = { id: taskMatch[2], wave: currentWave, files: [], parallel: false }
      continue
    }
    if (curTask) {
      const filesMatch = line.match(/\*\*Files\*\*:\s*(.+)/i)
      if (filesMatch) {
        curTask.files = filesMatch[1].split(',').map(s => s.replace(/`/g, '').trim()).filter(Boolean)
      }
      if (/\*\*Parallel\*\*:\s*Yes/i.test(line)) {
        curTask.parallel = true
        const list = waveParallelFiles.get(curTask.wave) || []
        list.push(curTask)
        waveParallelFiles.set(curTask.wave, list)
      }
    }
  }

  const parallelConflicts = []
  for (const [wave, tasks] of waveParallelFiles.entries()) {
    const seen = new Map()
    for (const t of tasks) {
      for (const f of t.files) {
        if (seen.has(f)) {
          parallelConflicts.push(`${wave}: ${seen.get(f)} & ${t.id} overlap on ${f}`)
        } else {
          seen.set(f, t.id)
        }
      }
    }
  }
  return { total, done, unchecked, parallelConflicts }
}

function cmdStatus(projectRoot) {
  const sddDir = path.join(projectRoot, '.sdd')
  const state = readJsonSafe(path.join(sddDir, 'state.json'))
  if (!state) {
    console.log(JSON.stringify({ phase: 'IDLE', active_feature: null, living_specs: [] }, null, 2))
    return
  }
  const feature = state.active_feature || state.feature
  const tasksInfo = feature ? parseTasks(path.join(sddDir, feature, 'tasks.md')) : null
  const specsDir = path.join(sddDir, 'specs')
  const livingSpecs = fs.existsSync(specsDir)
    ? fs.readdirSync(specsDir).filter(f => f.endsWith('.md') && f !== 'INDEX.md')
    : []
  console.log(JSON.stringify({
    active_feature: feature,
    phase: state.phase,
    gates: {
      spec_approved: Boolean(state.spec_approved),
      plan_approved: Boolean(state.plan_approved),
      red_verified: Boolean(state.red_verified),
      green_verified: Boolean(state.green_verified)
    },
    tasks: tasksInfo,
    living_specs: livingSpecs
  }, null, 2))
}

function cmdCheckGate(targetPhase, projectRoot) {
  if (!targetPhase) fail('Usage: check-gate <PLAN_DRAFTING|TDD_RED|TDD_GREEN|VERIFY_DONE|DONE> [projectRoot]')
  const sddDir = path.join(projectRoot, '.sdd')
  const state = readJsonSafe(path.join(sddDir, 'state.json'))
  if (!state) fail(`Missing ${path.join(sddDir, 'state.json')}`)

  const feature = state.active_feature || state.feature
  const tasksInfo = feature ? parseTasks(path.join(sddDir, feature, 'tasks.md')) : { total: 0, done: 0, unchecked: [], parallelConflicts: [] }

  if (['PLAN_DRAFTING', 'TDD_RED', 'TDD_GREEN', 'VERIFY_DONE', 'DONE'].includes(targetPhase) && !state.spec_approved) {
    fail(`Gate blocked for ${targetPhase}: spec_approved is false. Complete sdd-spec first.`)
  }
  if (['TDD_RED', 'TDD_GREEN', 'VERIFY_DONE', 'DONE'].includes(targetPhase)) {
    if (!state.plan_approved) fail(`Gate blocked for ${targetPhase}: plan_approved is false. Complete sdd-plan first.`)
    if (tasksInfo.parallelConflicts.length > 0) {
      fail(`Parallel file ownership conflicts detected:\n  - ${tasksInfo.parallelConflicts.join('\n  - ')}`)
    }
  }
  if (['TDD_GREEN', 'VERIFY_DONE', 'DONE'].includes(targetPhase) && !state.red_verified) {
    fail(`Gate blocked for ${targetPhase}: red_verified is false. Run tdd-red first.`)
  }
  if (['VERIFY_DONE', 'DONE'].includes(targetPhase)) {
    if (!state.green_verified) fail(`Gate blocked for ${targetPhase}: green_verified is false. Complete tdd-green first.`)
    if (tasksInfo.unchecked.length > 0) {
      fail(`Gate blocked for ${targetPhase}: unchecked tasks remain in tasks.md: ${tasksInfo.unchecked.join(', ')}`)
    }
  }
  console.log(`[SDD-GATE PASS] Target=${targetPhase}, feature=${feature}, tasks=${tasksInfo.done}/${tasksInfo.total}`)
}

function walkFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (['node_modules', 'dist', 'build', 'target', '.git', '.sdd', '__pycache__', '.venv'].includes(entry.name)) continue
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) walkFiles(full, out)
    else out.push(full)
  }
  return out
}

function cmdAntiBluff(projectRoot, opts) {
  const maxJavaLines = opts.maxJavaLines ? Number(opts.maxJavaLines) : null
  const banRegex = opts.banRegex ? new RegExp(opts.banRegex, 'i') : null
  const files = walkFiles(projectRoot)
  const stubPattern = /\b(TODO|FIXME|NotImplementedError|UnsupportedOperationException)\b/
  const skipPattern = /(@Disabled|@Ignore|\.(skip|only)\(|test\.skip\(|pytest\.mark\.skip)/
  const violations = []

  for (const file of files) {
    if (!/\.(java|js|mjs|ts|tsx|vue|py|go|rs)$/.test(file)) continue
    const rel = path.relative(projectRoot, file)
    const isTest = /(^|\/)(test|tests|__tests__|spec)(\/|$)|\.(test|spec)\./i.test(rel)
    const content = fs.readFileSync(file, 'utf-8')
    const lines = content.split('\n')

    if (!isTest) {
      if (maxJavaLines && file.endsWith('.java') && lines.length > maxJavaLines) {
        violations.push(`MAX_LINES(${lines.length}>${maxJavaLines}): ${rel}`)
      }
      lines.forEach((line, idx) => {
        if (stubPattern.test(line)) violations.push(`STUB(${rel}:${idx + 1}): ${line.trim()}`)
        if (banRegex && banRegex.test(line)) violations.push(`BANNED_TERM(${rel}:${idx + 1}): ${line.trim()}`)
      })
    } else {
      lines.forEach((line, idx) => {
        if (skipPattern.test(line)) violations.push(`TEST_SKIP(${rel}:${idx + 1}): ${line.trim()}`)
      })
    }
  }

  if (violations.length > 0) {
    fail(`Anti-bluff scan found ${violations.length} violation(s):\n${violations.slice(0, 30).join('\n')}`)
  }
  console.log(`[SDD-GATE PASS] Anti-bluff scan clean across ${files.length} files.`)
}

function cmdMergeSpec(feature, domain, projectRoot) {
  if (!feature) fail('Usage: merge-spec <feature> [domain] [projectRoot]')
  const sddDir = path.join(projectRoot, '.sdd')
  const specPath = path.join(sddDir, feature, 'spec.md')
  if (!fs.existsSync(specPath)) fail(`Missing spec file: ${specPath}`)

  const specContent = fs.readFileSync(specPath, 'utf-8')
  const domainName = (domain || feature).replace(/[^a-zA-Z0-9_-]/g, '-').toLowerCase()
  const specsDir = path.join(sddDir, 'specs')
  fs.mkdirSync(specsDir, { recursive: true })

  const targetPath = path.join(specsDir, `${domainName}.md`)
  const now = new Date().toISOString()
  const deltaMatch = specContent.match(/##\s+Living Spec Delta[\s\S]*$/i)
  const payload = deltaMatch ? deltaMatch[0].trim() : specContent.trim()
  const entry = `\n## Feature Update: ${feature} (${now})\n\n${payload}\n`

  if (!fs.existsSync(targetPath)) {
    fs.writeFileSync(targetPath, `# Living Spec — ${domainName}\n\n> Auto-maintained by \`sdd-gate.js merge-spec\`. Represents the current shipped behavior for domain \`${domainName}\`.\n${entry}`, 'utf-8')
  } else {
    fs.appendFileSync(targetPath, entry, 'utf-8')
  }

  const indexPath = path.join(specsDir, 'INDEX.md')
  const domainFiles = fs.readdirSync(specsDir).filter(f => f.endsWith('.md') && f !== 'INDEX.md').sort()
  const indexBody = [
    '# Living Specs Index',
    '',
    `Last Updated: ${now}`,
    '',
    ...domainFiles.map(f => `- [${f.replace(/\.md$/, '')}](./${f})`)
  ].join('\n') + '\n'
  fs.writeFileSync(indexPath, indexBody, 'utf-8')
  console.log(`[SDD-GATE PASS] Merged ${feature} into .sdd/specs/${domainName}.md and updated INDEX.md`)
}

switch (cmd) {
  case 'status':
    cmdStatus(path.resolve(args[0] || process.cwd()))
    break
  case 'check-gate':
    cmdCheckGate(args[0], path.resolve(args[1] || process.cwd()))
    break
  case 'anti-bluff': {
    const opts = {}
    let root = process.cwd()
    for (const a of args) {
      if (a.startsWith('--max-java-lines=')) opts.maxJavaLines = a.split('=')[1]
      else if (a.startsWith('--ban-regex=')) opts.banRegex = a.slice('--ban-regex='.length)
      else root = a
    }
    cmdAntiBluff(path.resolve(root), opts)
    break
  }
  case 'merge-spec':
    cmdMergeSpec(args[0], args[1], path.resolve(args[2] || process.cwd()))
    break
  default:
    fail('Unknown command. Use: status | check-gate | anti-bluff | merge-spec')
}

// Feature list rules shared by the Astro pages (src/lib/features.ts) and the build gate
// (scripts/check-features.mjs). Plain JS so node can import it without a build step.
// Context: src/data/features.yaml is the one source for the home page list and /features/.
// Rules: an entry with no valid evidence is an error; evidence ids are checked against the
// generated site data (commands.json, mcp-tools.json) and the repository when those exist.
// Do not: loosen a check to make an entry pass; add the proof instead.
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { parse } from 'yaml';

/** Feature areas in display order. `tone` picks the layer colour of the pad dot. */
export const AREAS = [
  { id: 'schematic', label: 'Schematic', tone: 'sch' },
  { id: 'layout', label: 'Board layout and routing', tone: 'pcb' },
  { id: 'libraries', label: 'Libraries and part search', tone: 'lib' },
  { id: 'rules', label: 'Rules and checks', tone: 'sch' },
  { id: 'view3d', label: '3D view', tone: 'pcb' },
  { id: 'outputs', label: 'Outputs and fabrication', tone: 'out' },
  { id: 'machines', label: 'CAM and machines', tone: 'out' },
  { id: 'assistant', label: 'Assistant and MCP', tone: 'lib' },
  { id: 'access', label: 'Accessibility and languages', tone: 'sch' },
  { id: 'browser', label: 'Browser build', tone: 'pcb' },
];

/** Status marks. The label is always shown as text next to the dot. */
export const STATUSES = {
  browser: 'Desktop and browser',
  available: 'Available',
  desktop: 'Desktop only',
};

const EVIDENCE = /^(command|mcp|test|issue|file):(\S.*)$/;

/** Lower-case slug for a feature id. Matches `feature_id` in xtask status-data. */
export { scanTests, browserStoryProvesDesignChange };

export function featureId(entry) {
  if (typeof entry?.id === 'string' && entry.id.trim()) return entry.id.trim();
  const text = `${entry.area ?? ''} ${entry.name ?? ''}`;
  let out = '';
  for (const c of text) {
    if (/[a-z0-9]/i.test(c)) out += c.toLowerCase();
    else if (!out.endsWith('-') && out.length > 0) out += '-';
  }
  return out.replace(/-+$/, '');
}
const BANNED = /\b(kicad|altium|eagle|easyeda|orcad|allegro|librepcb|diptrace|proteus|autodesk|fusion 360)\b/i;

/**
 * Summary wording that claims the browser build can change the design.
 * Covers change the/your design and edit the/your board.
 */
export const DESIGN_CHANGE_CLAIM =
  /\b(change\s+(the|your)\s+design|edit\s+(the|your)\s+board)\b/i;

/** Guided tours summary wording that claims every step highlights a control. */
const GUIDED_TOUR_STEP_OVERCLAIM = /\b(each|every) control in turn\b/i;

/** Rust patterns that show the test edits the design, not only names a change in chat. */
const DESIGN_CHANGE_PROOF = /"component\.add"|component\.add\b|tool_call\s*\([^)]*"component\./;

/** The cited test runs the browser build, not only a mixed desktop and browser file. */
const BROWSER_TEST_SETUP = /app_in\s*\(\s*true\s*\)|app\.browser\s*=\s*true/;

/** Body of one #[test] fn, from its `fn` line through the closing brace. */
function testFnBody(lines, fnLine) {
  let depth = 0;
  let started = false;
  const parts = [];
  for (let i = fnLine; i < lines.length; i++) {
    for (const ch of lines[i]) {
      if (ch === '{') {
        depth++;
        started = true;
      } else if (ch === '}') depth--;
    }
    if (started) parts.push(lines[i]);
    if (started && depth === 0) break;
  }
  return parts.join('\n');
}

/**
 * Maps test function names to the file that defines them and that function body.
 * Same rules as xtask status-data `scan_tests`.
 * @param {string} repoRoot
 * @returns {Map<string, { file: string, fileText: string, body: string }>}
 */
function scanTests(repoRoot) {
  const out = new Map();
  if (!repoRoot || !existsSync(join(repoRoot, 'Cargo.toml'))) return out;
  const root = repoRoot.replace(/\\/g, '/').replace(/\/$/, '');

  const indexFile = (path) => {
    const text = readFileSync(path, 'utf8');
    const rel = path.replace(/\\/g, '/').replace(`${root}/`, '');
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const after = lines[i].trimStart().match(/^fn ([\w]+)/);
      if (!after) continue;
      const fname = after[1];
      const from = Math.max(0, i - 3);
      const isTest = lines.slice(from, i).some((l) => l.includes('#[test]') || l.includes('::test]'));
      if (!isTest || !fname) continue;
      out.set(fname, { file: rel, fileText: text, body: testFnBody(lines, i) });
    }
  };

  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (name === 'target' || name === 'node_modules' || name === 'fixtures') continue;
      if (statSync(p).isDirectory()) walk(p);
      else if (name.endsWith('.rs')) indexFile(p);
    }
  };
  for (const d of ['crates', 'apps']) if (existsSync(join(repoRoot, d))) walk(join(repoRoot, d));
  return out;
}

/** True when the cited test body runs the browser build and records a design edit. */
function browserStoryProvesDesignChange(meta) {
  if (!meta || !BROWSER_TEST_SETUP.test(meta.body)) return false;
  return DESIGN_CHANGE_PROOF.test(meta.body);
}

/** All Rust source text under crates/ and apps/, or null outside a full checkout. */
function rustSource(repoRoot) {
  if (!repoRoot || !existsSync(join(repoRoot, 'Cargo.toml'))) return null;
  const parts = [];
  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (name === 'target' || name === 'node_modules') continue;
      if (statSync(p).isDirectory()) walk(p);
      else if (name.endsWith('.rs')) parts.push(readFileSync(p, 'utf8'));
    }
  };
  for (const d of ['crates', 'apps']) if (existsSync(join(repoRoot, d))) walk(join(repoRoot, d));
  return parts.join('\n');
}

function readJson(path) {
  return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : null;
}

/**
 * Parse and validate features.yaml text. Returns the entries; throws one Error that lists
 * every problem so a contributor fixes them in one pass.
 * @param {string} text
 * @param {{ dataDir?: string, repoRoot?: string }} [opts]
 */
export function parseFeatures(text, opts = {}) {
  const list = parse(text);
  const problems = [];
  if (!Array.isArray(list)) throw new Error('features.yaml must be a list of entries');
  const areaIds = new Set(AREAS.map((a) => a.id));
  const commands = opts.dataDir ? readJson(join(opts.dataDir, 'commands.json')) : null;
  const tools = opts.dataDir ? readJson(join(opts.dataDir, 'mcp-tools.json')) : null;
  const commandIds = commands ? new Set((commands.commands ?? commands).map((c) => c.id)) : null;
  const toolNames = tools ? new Set((tools.tools ?? tools).map((t) => t.name)) : null;
  const rust = rustSource(opts.repoRoot);
  const tests = scanTests(opts.repoRoot);
  const seen = new Set();
  const keyCount = {};

  list.forEach((e, i) => {
    const where = `entry ${i + 1} (${e?.name ?? 'no name'})`;
    for (const f of ['area', 'name', 'summary', 'status']) {
      if (typeof e?.[f] !== 'string' || !e[f].trim()) problems.push(`${where}: missing ${f}`);
    }
    if (e.area && !areaIds.has(e.area)) problems.push(`${where}: unknown area ${e.area}`);
    if (e.status && !(e.status in STATUSES)) problems.push(`${where}: unknown status ${e.status}`);
    if (seen.has(`${e.area}/${e.name}`)) problems.push(`${where}: duplicate name in area`);
    seen.add(`${e.area}/${e.name}`);
    if (e.key) keyCount[e.area] = (keyCount[e.area] ?? 0) + 1;
    if (BANNED.test(`${e.name} ${e.summary}`)) problems.push(`${where}: names another tool`);
    if (typeof e.summary === 'string' && /[–—]/.test(e.summary)) problems.push(`${where}: dash in summary`);
    if (
      e.area === 'access' &&
      e.name === 'Guided tours' &&
      typeof e.summary === 'string' &&
      GUIDED_TOUR_STEP_OVERCLAIM.test(e.summary)
    ) {
      problems.push(
        `${where}: summary claims highlighting each control in turn but spotlight stories do not prove that`,
      );
    }
    if (e.status === 'browser' && typeof e.summary === 'string' && DESIGN_CHANGE_CLAIM.test(e.summary)) {
      const browserStory = (e.evidence ?? []).some((ev) => {
        const m = EVIDENCE.exec(String(ev));
        if (!m || m[1] !== 'test') return false;
        return browserStoryProvesDesignChange(tests.get(m[2]));
      });
      if (!browserStory) {
        problems.push(
          `${where}: status browser but summary claims design changes without a browser story`,
        );
      }
    }
    const issues = Array.isArray(e?.issues) ? e.issues : [];
    if (issues.length === 0) {
      problems.push(`${where}: no issues listed`);
    }
    if (!Array.isArray(e.evidence) || e.evidence.length === 0) {
      problems.push(`${where}: no evidence`);
      return;
    }
    for (const ev of e.evidence) {
      const m = EVIDENCE.exec(String(ev));
      if (!m) {
        problems.push(`${where}: bad evidence "${ev}" (use command:, mcp:, test:, issue:#N or file:)`);
        continue;
      }
      const [, kind, id] = m;
      if (kind === 'command' && commandIds && !commandIds.has(id)) problems.push(`${where}: command ${id} not in commands.json`);
      if (kind === 'mcp' && toolNames && !toolNames.has(id) && !(commandIds && commandIds.has(id))) problems.push(`${where}: tool ${id} not in mcp-tools.json`);
      if (kind === 'test' && rust && !new RegExp(`fn ${id}\\b`).test(rust)) problems.push(`${where}: test ${id} not found in crates or apps`);
      if (kind === 'issue' && !/^#\d+$/.test(id)) problems.push(`${where}: issue evidence must look like issue:#123`);
      if (kind === 'file' && opts.repoRoot && existsSync(join(opts.repoRoot, 'Cargo.toml')) && !existsSync(join(opts.repoRoot, id))) {
        problems.push(`${where}: file ${id} not found in the repository`);
      }
    }
  });
  for (const [area, n] of Object.entries(keyCount)) if (n > 4) problems.push(`area ${area}: ${n} key entries, at most 4`);
  for (const a of AREAS) if (!list.some((e) => e.area === a.id)) problems.push(`area ${a.id} has no entries`);
  if (problems.length) throw new Error(`features.yaml:\n  ${problems.join('\n  ')}`);
  return list;
}

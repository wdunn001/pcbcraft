// Contract tests for make-screens.mjs capture instructions and MANIFEST.md (issues #2103, #3479).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  MANIFEST_TABLE_HEAD,
  manifestMarkdown,
  manifestPreamble,
} from './screen-manifest-preamble.mjs';
import { guideManifestRows } from './guide-manifest-rows.mjs';
import sharp from 'sharp';

const here = dirname(fileURLToPath(import.meta.url));
const siteRoot = join(here, '..');
const manifestPath = join(siteRoot, 'src', 'assets', 'screens', 'MANIFEST.md');
const makeScreensPath = join(here, 'make-screens.mjs');
const screensCatalogPath = join(siteRoot, 'src', 'data', 'screens.json');
const shotsCatalogPath = join(siteRoot, 'shots.json');
const reshootPath = join(here, 'reshoot.sh');

const RESHOOT = 'site/scripts/reshoot.sh';

function preambleBeforeTable(markdown) {
  const i = markdown.indexOf(MANIFEST_TABLE_HEAD);
  assert.ok(i >= 0, 'manifest must include the table header');
  return markdown.slice(0, i);
}

function manifestTableRows(markdown) {
  const head = `${MANIFEST_TABLE_HEAD}\n|---|---|---|\n`;
  const start = markdown.indexOf(head);
  assert.ok(start >= 0, 'manifest must include the table header row');
  const after = markdown.slice(start + head.length);
  const end = after.indexOf('\n\nSlots');
  const table = end >= 0 ? after.slice(0, end) : after.trimEnd();
  return table.split('\n').filter((line) => line.length > 0);
}

function scriptHeaderComment(script) {
  const end = script.indexOf('\nimport ');
  assert.ok(end > 0, 'make-screens.mjs must have a header comment before imports');
  return script.slice(0, end);
}

test('usage_error_points_to_reshoot_sh', () => {
  const script = readFileSync(makeScreensPath, 'utf8');
  const match = script.match(/throw new Error\('usage:[^']+'\)/);
  assert.ok(match, 'usage error must be a string throw new Error');
  assert.match(match[0], new RegExp(RESHOOT.replaceAll('/', '\\/')));
  assert.doesNotMatch(match[0], /cargo xtask screenshots/);
});

test('missing_capture_error_points_to_reshoot_sh', () => {
  const script = readFileSync(makeScreensPath, 'utf8');
  assert.match(
    script,
    /throw new Error\(`missing capture \$\{file\}; run site\/scripts\/reshoot\.sh`\)/,
  );
  const throws = [...script.matchAll(/throw new Error\([^)]+\)/g)].map((m) => m[0]);
  for (const line of throws) {
    if (line.includes('missing capture')) {
      assert.doesNotMatch(line, /cargo xtask screenshots/);
    }
  }
});

test('guide_shots_note_matches_script_header', () => {
  const script = readFileSync(makeScreensPath, 'utf8');
  const header = scriptHeaderComment(script);
  assert.match(header, new RegExp(RESHOOT.replaceAll('/', '\\/')));
  assert.doesNotMatch(header, /cargo xtask screenshots/);

  const catalog = JSON.parse(readFileSync(screensCatalogPath, 'utf8'));
  assert.ok(catalog._note, 'screens.json _note documents the capture source');
  assert.match(catalog._note, new RegExp(RESHOOT.replaceAll('/', '\\/')));
  assert.doesNotMatch(catalog._note, /cargo xtask screenshots/);
});

test('manifest_md_matches_script_output', () => {
  const text = readFileSync(manifestPath, 'utf8');
  const rows = manifestTableRows(text);
  assert.equal(text, manifestMarkdown(rows));
  assert.equal(preambleBeforeTable(text), manifestPreamble());

  const script = readFileSync(makeScreensPath, 'utf8');
  assert.match(
    script,
    /writeFileSync\(join\(shots,\s*'MANIFEST\.md'\),\s*manifestMarkdown\(rows\)\)/,
    'make-screens.mjs must write MANIFEST.md through manifestMarkdown(rows)',
  );
  assert.doesNotMatch(text, /cargo xtask screenshots/);
  assert.doesNotMatch(text, /guide-shots\.json/);
});

test('reshoot_workflow_covers_site_only_shots', () => {
  const shots = JSON.parse(readFileSync(shotsCatalogPath, 'utf8'));
  const names = new Set((shots.shots ?? []).map((entry) => entry.name));
  for (const id of ['site-layout-routed', 'site-rules', 'site-export']) {
    assert.ok(names.has(id), `${id} must be listed in site/shots.json for reshoot.sh`);
  }
  const reshoot = readFileSync(reshootPath, 'utf8');
  assert.match(reshoot, /site\/shots\.json/);
  assert.match(reshoot, /render_the_shot_catalog/);
  assert.match(reshoot, /make-screens\.mjs --captures/);
  assert.match(reshoot, /--site-only/);
});

test('make_screens_lists_guide_rows_from_committed_png_sizes', async () => {
  const script = readFileSync(makeScreensPath, 'utf8');
  assert.match(script, /guideManifestRows/);
  assert.doesNotMatch(script, /guide-shots\.json/);

  const guideDir = join(siteRoot, 'src', 'assets', 'guide');
  const expected = await guideManifestRows(guideDir);
  const text = readFileSync(manifestPath, 'utf8');
  const rows = manifestTableRows(text);
  const guideRows = rows.filter((line) => line.includes('| guide/'));
  assert.deepEqual(guideRows, expected);
});

test('guide_manifest_rows_match_committed_image_sizes', async () => {
  const text = readFileSync(manifestPath, 'utf8');
  const guideRows = manifestTableRows(text).filter((line) => line.includes('| guide/'));
  const guideDir = join(siteRoot, 'src', 'assets', 'guide');
  for (const line of guideRows) {
    const parts = line
      .split('|')
      .map((cell) => cell.trim())
      .filter((cell) => cell.length > 0);
    const id = parts[0];
    const size = parts[2];
    assert.match(id, /^guide\//);
    const name = id.slice('guide/'.length);
    const meta = await sharp(join(guideDir, `${name}.png`)).metadata();
    assert.equal(size, `${meta.width} x ${meta.height}`, id);
  }
});
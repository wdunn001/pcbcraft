// Contract tests for make-screens.mjs capture instructions and MANIFEST.md (issues #2103, #3479, #3959).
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

const here = dirname(fileURLToPath(import.meta.url));
const siteRoot = join(here, '..');
const repoRoot = join(siteRoot, '..');
const manifestPath = join(siteRoot, 'src', 'assets', 'screens', 'MANIFEST.md');
const makeScreensPath = join(here, 'make-screens.mjs');
const screensCatalogPath = join(siteRoot, 'src', 'data', 'screens.json');
const shotsCatalogPath = join(siteRoot, 'shots.json');
const reshootPath = join(here, 'reshoot.sh');
const siteCatalogRsPath = join(
  repoRoot,
  'crates',
  'ui-egui',
  'src',
  'shots',
  'site_catalog.rs',
);

const RESHOOT = 'site/scripts/reshoot.sh';
const SITE_SHOTS_JSON = 'site/shots.json';

/** Shell executable text: drop comment-only lines and inline # comments. */
function shellExecutableText(script) {
  return script
    .split('\n')
    .filter((line) => !line.trimStart().startsWith('#'))
    .map((line) => {
      const i = line.indexOf('#');
      return i >= 0 ? line.slice(0, i).trimEnd() : line;
    })
    .join('\n');
}

/** PCBCRAFT_SHOT_CATALOG value from executable reshoot.sh lines, or null when unset. */
function reshootExecutableShotCatalog(script) {
  const code = shellExecutableText(script);
  const m = code.match(
    /PCBCRAFT_SHOT_CATALOG=(?:"([^"]+)"|'([^']+)'|([^\s\\]+))/,
  );
  if (!m) return null;
  return m[1] ?? m[2] ?? m[3];
}

/** Rust executable text: drop line comments, block comments, and inline // comments. */
function rustExecutableText(rs) {
  const noBlocks = rs.replace(/\/\*[\s\S]*?\*\//g, '\n');
  return noBlocks
    .split('\n')
    .filter((line) => !line.trimStart().startsWith('//'))
    .map((line) => {
      const i = line.indexOf('//');
      return i >= 0 ? line.slice(0, i).trimEnd() : line;
    })
    .join('\n');
}

function defaultShotCatalogInSiteCatalogRs(rs) {
  return /std::env::var\("PCBCRAFT_SHOT_CATALOG"\)\.unwrap_or\("site\/shots\.json"\.into\(\)\)/.test(
    rustExecutableText(rs),
  );
}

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

test('comment_only_shot_path_does_not_satisfy_reshoot_catalog_check', () => {
  const fake = `#!/bin/sh
# The catalog is site/shots.json per the header comment only.
cargo test render_the_shot_catalog -- --ignored
`;
  assert.match(fake, /site\/shots\.json/);
  assert.equal(reshootExecutableShotCatalog(fake), null);
  assert.doesNotMatch(shellExecutableText(fake), /site\/shots\.json/);
});

test('comment_only_site_shots_default_in_site_catalog_rs_does_not_satisfy_check', () => {
  const fake = `fn render_the_shot_catalog() {
    // let catalog = std::env::var("PCBCRAFT_SHOT_CATALOG").unwrap_or("site/shots.json".into());
    let catalog = std::env::var("PCBCRAFT_SHOT_CATALOG").unwrap_or("other/catalog.json".into());
}
`;
  assert.match(fake, /site\/shots\.json/);
  assert.ok(
    !defaultShotCatalogInSiteCatalogRs(fake),
    'a commented-out site/shots.json default must not satisfy the check',
  );
});

test('default_shot_catalog_in_site_catalog_rs_stays_site_shots_json', () => {
  const rs = readFileSync(siteCatalogRsPath, 'utf8');
  assert.ok(
    defaultShotCatalogInSiteCatalogRs(rs),
    'render_the_shot_catalog must default PCBCRAFT_SHOT_CATALOG to site/shots.json',
  );
});

test('reshoot_sh_points_pcbcraft_shot_catalog_at_site_shots_json', () => {
  const reshoot = readFileSync(reshootPath, 'utf8');
  const catalog = reshootExecutableShotCatalog(reshoot);
  if (catalog !== null) {
    assert.equal(catalog, SITE_SHOTS_JSON);
  }
});

test('reshoot_workflow_covers_site_only_shots', () => {
  const shots = JSON.parse(readFileSync(shotsCatalogPath, 'utf8'));
  const names = new Set((shots.shots ?? []).map((entry) => entry.name));
  for (const id of ['site-layout-routed', 'site-rules', 'site-export']) {
    assert.ok(names.has(id), `${id} must be listed in site/shots.json for reshoot.sh`);
  }
  const reshoot = readFileSync(reshootPath, 'utf8');
  const executable = shellExecutableText(reshoot);
  assert.match(executable, /render_the_shot_catalog/);
  assert.match(executable, /make-screens\.mjs --captures/);
  const catalog = reshootExecutableShotCatalog(reshoot);
  if (catalog !== null) {
    assert.equal(catalog, SITE_SHOTS_JSON);
  } else {
    const rs = readFileSync(siteCatalogRsPath, 'utf8');
    assert.ok(
      defaultShotCatalogInSiteCatalogRs(rs),
      'when reshoot.sh does not set PCBCRAFT_SHOT_CATALOG, site_catalog.rs must default to site/shots.json',
    );
  }
});
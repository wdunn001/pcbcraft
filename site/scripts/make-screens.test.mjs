// Keeps the committed MANIFEST.md preamble aligned with make-screens.mjs (issue #2103).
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
const manifestPath = join(here, '..', 'src', 'assets', 'screens', 'MANIFEST.md');
const makeScreensPath = join(here, 'make-screens.mjs');

function preambleBeforeTable(markdown) {
  const i = markdown.indexOf(MANIFEST_TABLE_HEAD);
  assert.ok(i >= 0, 'manifest must include the table header');
  return markdown.slice(0, i);
}

test('screen_manifest_preamble_matches_reshoot_not_xtask_screenshots', () => {
  const text = readFileSync(manifestPath, 'utf8');
  const expected = manifestPreamble();
  assert.equal(preambleBeforeTable(text), expected);
  assert.equal(preambleBeforeTable(manifestMarkdown([])), expected);

  const script = readFileSync(makeScreensPath, 'utf8');
  assert.match(
    script,
    /writeFileSync\(join\(shots,\s*'MANIFEST\.md'\),\s*manifestMarkdown\(rows\)\)/,
    'make-screens.mjs must write MANIFEST.md through manifestMarkdown(rows)',
  );

  assert.doesNotMatch(
    text,
    /cargo xtask screenshots/,
    'MANIFEST.md must not name the old capture command',
  );
  assert.doesNotMatch(
    text,
    /guide-shots\.json/,
    'MANIFEST.md must not reference the removed guide crop catalog',
  );
});

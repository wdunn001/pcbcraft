// Ensures the showcase and rules feature pages advertise DC probe captures.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (rel) => readFileSync(join(root, rel), 'utf8');
const catalog = JSON.parse(read('src/data/screens.json'));

test('showcase probe captures are in the screen catalog with DC alt text', () => {
  for (const id of ['showcase-analyze', 'showcase-schematic-probes']) {
    const entry = catalog.images[id];
    assert.ok(entry, `${id} is listed in screens.json`);
    assert.match(entry.alt, /DC/i, `${id} alt mentions DC`);
    assert.match(entry.alt, /probe/i, `${id} alt mentions probes`);
  }
  assert.equal(catalog.slots['feature-rules'], 'rules', 'rules hero uses the net-classes rules capture');
});

test('marketing pages claim DC probe readings only', () => {
  const showcase = read('src/pages/showcase/index.astro');
  assert.match(showcase, /showcase-analyze/, 'showcase page shows Analyze capture');
  assert.match(showcase, /showcase-schematic-probes/, 'showcase page shows schematic probes');
  assert.match(showcase, /DC only/i, 'showcase page limits claims to DC');

  const rules = read('src/pages/features/[area].astro');
  assert.match(rules, /area\.id === 'rules'/, 'rules area section exists');
  assert.match(rules, /DC/i, 'rules area mentions DC');
  assert.match(rules, /showcase-schematic-probes/, 'rules area shows schematic probes');
  assert.match(
    rules,
    /probe-closer-grid/,
    'rules probe section uses a grid wide enough for the Analyze capture',
  );
});
// Home page copy must match the docs it links to. Test names: home_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const siteDir = join(here, '..');
const guidePath = 'docs/guide/getting-started/';

test('home_guide_card_matches_getting_started_blurb', () => {
  const home = JSON.parse(
    readFileSync(join(siteDir, 'src', 'content', 'copy', 'home.json'), 'utf8'),
  );
  const index = readFileSync(
    join(siteDir, 'src', 'content', 'docs', 'docs', 'index.mdx'),
    'utf8',
  );
  const match = index.match(
    /title="Install and open" href="guide\/getting-started\/" description="([^"]+)"/,
  );
  assert.ok(match, 'docs index should describe the getting started page');
  const guide = home.docs.cards.find((card) => card.path === guidePath);
  assert.ok(guide, 'home page should link to the getting started guide');
  assert.equal(guide.body, match[1]);
  assert.doesNotMatch(guide.body, /sample board/i);
});
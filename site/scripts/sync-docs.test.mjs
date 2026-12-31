// Unit tests for guide publishing in sync-docs.mjs. Test names: render_guide_* and sync_guide_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderGuide, syncGuide } from './sync-docs.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const siteDir = join(here, '..');

test('render_guide_turns_ui_keys_and_shot_links_into_markdown', () => {
  const english = { 'menu.file': 'File', 'menu.file.save': 'Save' };
  const body = 'Pick {{ui:menu.file}} then {{ui:menu.file.save}}. ![tabs](shot:start-tabs)';
  const out = renderGuide(body, english);
  assert.match(out, /\*\*File\*\* then \*\*Save\*\*/);
  assert.match(out, /\]\(\.\.\/\.\.\/\.\.\/\.\.\/assets\/guide\/start-tabs\.png\)/);
});

test('render_guide_refuses_an_unknown_ui_key', () => {
  assert.throws(() => renderGuide('{{ui:missing}}', {}), /unknown ui key/);
});

test('sync_guide_writes_getting_started_with_a_relative_howto_link', () => {
  const count = syncGuide();
  assert.ok(count >= 3);
  const page = join(siteDir, 'src', 'content', 'docs', 'docs', 'guide', 'getting-started.md');
  assert.ok(existsSync(page));
  const text = readFileSync(page, 'utf8');
  assert.match(text, /title: "Install and open"/);
  assert.match(text, /generated: docs\/guide\/en\/start\/getting-started\.md/);
});
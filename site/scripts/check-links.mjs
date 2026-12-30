// Link gate over the built site. Context: reads every dist/**/*.html, takes each href and src
// that starts with the configured base (SITE_BASE, default /) and checks the target
// file exists in dist/, and that a `#anchor` names an id on that page. Also fails on root-absolute links that skip the base.
// Run: `SITE_BASE=/ node scripts/check-links.mjs` after `npm run build`.
// Test: `download_names_match_release_assets` (node --test scripts/check-links.mjs).
// Do not: follow external links (no network in CI for this check).
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import {
  assertDownloadCatalogMatchesReleaseWorkflow,
  downloadAssetNames,
  parseLatestDownloadNames,
} from '../src/lib/release-downloads.js';
import { astroDocRedirects } from './doc-redirects.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const siteRoot = join(here, '..');
const repoRoot = join(siteRoot, '..');
const dist = join(siteRoot, 'dist');
const rawBase = process.env.SITE_BASE || '/';
const base = rawBase === '/' ? '/' : `/${rawBase.replace(/^\/+|\/+$/g, '')}/`;

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) yield* walk(p);
    else if (p.endsWith('.html')) yield p;
  }
}

// Paths the deploy step fills outside the Astro build (the browser app under demo/).
const separate = ['demo/'];

export function runLinkGate() {
  const problems = [];
  let checked = 0;
  for (const file of walk(dist)) {
    const html = readFileSync(file, 'utf8');
    for (const m of html.matchAll(/\s(?:href|src)="([^"#?]*)(?:[#?][^"]*)?"/g)) {
      const link = m[1];
      if (!link.startsWith('/') || link.startsWith('//')) continue;
      checked++;
      if (!link.startsWith(base)) {
        problems.push(`${file}: ${link} skips the base ${base}`);
        continue;
      }
      const rel = link.slice(base.length);
      if (separate.some((p) => rel === p || rel.startsWith(p))) continue;
      const target = join(dist, rel);
      const ok = existsSync(target) && (statSync(target).isFile() || existsSync(join(target, 'index.html')));
      if (!ok) problems.push(`${file}: ${link} not found in dist`);
    }
  }
  const anchors = anchorProblems([...walk(dist)]);
  checked += anchors.checked;
  problems.push(...anchors.problems);
  if (problems.length) {
    console.error(problems.join('\n'));
    process.exit(1);
  }
  console.log(`links ok: ${checked} internal references, base ${base}`);
}

/** Every `#anchor` link to a built page, relative or under the base, names an id on that page. */
export function anchorProblems(files, readPage = (f) => readFileSync(f, 'utf8'), exists = existsSync) {
  const problems = [];
  let checked = 0;
  for (const file of files) {
    for (const m of readPage(file).matchAll(/\shref="([^"?]*)#([^"]+)"/g)) {
      const [, link, hash] = m;
      if (/^([a-z][a-z0-9+.-]*:|\/\/)/i.test(link) || hash === '_top') continue;
      let target = !link ? file : link.startsWith('/') ? join(dist, link.slice(base.length)) : resolve(dirname(file), link);
      if (!target.endsWith('.html')) target = join(target, 'index.html');
      if (!exists(target)) continue;
      checked++;
      const id = decodeURIComponent(hash);
      if (!readPage(target).includes(`id="${id}"`)) problems.push(`${file}: ${link}#${id} has no such anchor`);
    }
  }
  return { problems, checked };
}

test('a_link_to_a_missing_anchor_fails', () => {
  const page = join(dist, 'a', 'index.html');
  const html = '<h2 id="here">x</h2><a href="#here">ok</a><a href="#gone">bad</a>';
  const result = anchorProblems([page], () => html, () => true);
  assert.equal(result.checked, 2);
  assert.equal(result.problems.length, 1);
});

function distPage(sitePath) {
  const rel = sitePath.startsWith(base) ? sitePath.slice(base.length) : sitePath.replace(/^\//, '');
  const target = join(dist, rel);
  return target.endsWith('.html') ? target : join(target, 'index.html');
}

test('each_guide_doc_redirect_has_a_page_that_points_at_the_new_url', () => {
  const redirects = astroDocRedirects(base);
  for (const [from, to] of Object.entries(redirects)) {
    const source = distPage(from);
    const dest = distPage(to);
    assert.ok(existsSync(dest), `redirect target missing: ${to}`);
    assert.ok(existsSync(source), `redirect source missing: ${from}`);
    const html = readFileSync(source, 'utf8');
    assert.ok(html.includes(to) || html.includes(to.replace(/\/$/, '')), `${from} does not point at ${to}`);
  }
});

test('download_names_match_release_assets', () => {
  const releaseYml = readFileSync(join(repoRoot, '.github/workflows/release.yml'), 'utf8');
  assertDownloadCatalogMatchesReleaseWorkflow(releaseYml);
  const catalog = new Set(downloadAssetNames());
  const builtDownload = join(dist, 'download/index.html');
  assert.ok(existsSync(builtDownload), 'build the site before test:links so download/index.html exists');
  const linked = new Set(parseLatestDownloadNames(readFileSync(builtDownload, 'utf8')));
  assert.deepEqual([...linked].sort(), [...catalog].sort());
});

const entry = process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (entry && process.env.NODE_TEST_CONTEXT === undefined) {
  runLinkGate();
}
// Link gate over the built site. Context: reads every dist/**/*.html, takes each href and src
// that starts with the configured base (SITE_BASE, default /) and checks the target
// file exists in dist/. Also fails on root-absolute links that skip the base.
// Run: `SITE_BASE=/ node scripts/check-links.mjs` after `npm run build`.
// Tests: `download_*` and `each_doc_redirect_*` (node --test scripts/check-links.mjs); the built
// page is compared with src/data/releases.json, the release data the same build read.
// Do not: follow external links (no network in CI for this check).
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import {
  assertDownloadCatalogMatchesReleaseWorkflow,
  downloadAssetNames,
  selectDownloads,
  unlistedDownloads,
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
  if (problems.length) {
    console.error(problems.join('\n'));
    process.exit(1);
  }
  console.log(`links ok: ${checked} internal references, base ${base}`);
}

const asset = (name) => ({ name, state: 'uploaded' });
const nightly = {
  tag_name: 'v0.1.0-nightly.2.1',
  prerelease: true,
  published_at: '2026-01-02T00:00:00Z',
  assets: ['pcbcraft-0.1.0-nightly.2.1-linux-x86_64.deb', 'SHA256SUMS.txt'].map(asset),
};
const older = { ...nightly, tag_name: 'v0.1.0-nightly.1.1', published_at: '2026-01-01T00:00:00Z' };
const rolling = { tag_name: 'main-latest', prerelease: true, published_at: '2026-01-03T00:00:00Z', assets: [] };
const stable = {
  tag_name: 'v0.1.0',
  prerelease: false,
  published_at: '2026-01-04T00:00:00Z',
  assets: ['pcbcraft-linux-x86_64.deb', 'SHA256SUMS.txt'].map(asset),
};
const hrefs = (picked) =>
  [...picked.groups.flatMap((g) => g.items), picked.checksums]
    .filter(Boolean)
    .map((i) => `href="${i.url}"`)
    .join(' ');

function distPage(sitePath) {
  const rel = sitePath.startsWith(base) ? sitePath.slice(base.length) : sitePath.replace(/^\//, '');
  const target = join(dist, rel);
  return target.endsWith('.html') ? target : join(target, 'index.html');
}

test('each_doc_redirect_has_a_page_that_points_at_the_new_url', () => {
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
  assert.ok(downloadAssetNames().includes('SHA256SUMS.txt'));
});

test('download_uses_newest_nightly_without_a_stable_release', () => {
  const data = { latest: null, releases: [older, rolling, nightly] };
  const picked = selectDownloads(data);
  assert.equal(picked.channel, 'nightly');
  assert.equal(picked.tag, nightly.tag_name);
  assert.deepEqual(picked.groups.map((g) => g.items.map((i) => i.name)), [
    ['pcbcraft-0.1.0-nightly.2.1-linux-x86_64.deb'],
  ]);
  assert.deepEqual(unlistedDownloads(hrefs(picked), data), []);
  assert.ok(!hrefs(picked).includes('releases/latest'));
});

test('download_switches_to_stable_names_when_a_stable_release_exists', () => {
  const data = { latest: stable, releases: [stable, nightly] };
  const picked = selectDownloads(data);
  assert.equal(picked.channel, 'stable');
  assert.match(hrefs(picked), /releases\/latest\/download\/pcbcraft-linux-x86_64\.deb/);
  assert.deepEqual(unlistedDownloads(hrefs(picked), data), []);
});

test('download_lists_nothing_without_release_data', () => {
  assert.equal(selectDownloads({ latest: null, releases: [rolling] }).channel, 'none');
  assert.equal(selectDownloads({ unavailable: true }).channel, 'unknown');
  assert.deepEqual(selectDownloads({ unavailable: true }).groups, []);
});

test('download_gate_reports_a_file_the_release_does_not_have', () => {
  const data = { latest: null, releases: [nightly] };
  const html =
    'href="https://x/releases/latest/download/pcbcraft-linux-x86_64.deb" ' +
    `href="https://x/releases/download/${nightly.tag_name}/pcbcraft-web.zip"`;
  assert.equal(unlistedDownloads(html, data).length, 2);
  const half = { ...nightly, assets: [{ name: 'pcbcraft-web.zip', state: 'starter' }] };
  const link = `href="https://x/releases/download/${half.tag_name}/pcbcraft-web.zip"`;
  assert.equal(unlistedDownloads(link, { releases: [half] }).length, 1);
});

test('download_page_lists_only_files_the_release_has', () => {
  const dataFile = join(siteRoot, 'src/data/releases.json');
  const builtDownload = join(dist, 'download/index.html');
  assert.ok(existsSync(builtDownload) && existsSync(dataFile), 'build the site before test:links');
  const data = JSON.parse(readFileSync(dataFile, 'utf8'));
  const html = readFileSync(builtDownload, 'utf8');
  assert.deepEqual(unlistedDownloads(html, data), []);
  const picked = selectDownloads(data);
  if (picked.checksums) assert.ok(html.includes(`href="${picked.checksums.url}"`), 'missing checksums');
  for (const group of picked.groups) {
    for (const item of group.items) assert.ok(html.includes(`href="${item.url}"`), `missing ${item.name}`);
  }
});

const entry = process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (entry && process.env.NODE_TEST_CONTEXT === undefined) {
  runLinkGate();
}
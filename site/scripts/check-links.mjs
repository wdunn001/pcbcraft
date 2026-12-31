// Link gate over the built site. Context: reads every dist/**/*.html, checks each href and src
// that points at the built tree. Root-absolute paths must use SITE_BASE; relative paths resolve
// from the page URL. External, protocol and fragment-only values are skipped.
// Run: `SITE_BASE=/ node scripts/check-links.mjs` after `npm run build`.
// Tests: node --test scripts/check-links.mjs (including link resolution fixtures).
// Do not: follow external links (no network in CI for this check).
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, existsSync, statSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { tmpdir } from 'node:os';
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

/** True when the attribute value is not checked as a path in dist/. */
export function shouldSkipLinkTarget(link) {
  if (!link) return true;
  if (link.startsWith('//')) return true;
  if (/^[a-z][a-z0-9+.-]*:/i.test(link)) return true;
  return false;
}

/** Maps a built HTML file to the site path of that page (pathname with trailing slash). */
export function distFileToPagePath(file, distDir, basePath) {
  const distRoot = distDir.replace(/\\/g, '/').replace(/\/$/, '');
  const html = file.replace(/\\/g, '/');
  const prefix = `${distRoot}/`;
  if (!html.startsWith(prefix)) throw new Error('html file is not under dist');
  let rel = html.slice(prefix.length);
  if (rel.endsWith('/index.html')) rel = rel.slice(0, -'index.html'.length);
  else if (rel.endsWith('.html')) rel = `${rel.slice(0, -'.html'.length)}/`;
  else if (rel && !rel.endsWith('/')) rel = `${rel}/`;
  if (basePath === '/') return `/${rel}`;
  return `${basePath}${rel}`.replace(/\/{2,}/g, '/');
}

/** Resolves an internal site pathname from a page path and a relative link. */
export function resolveInternalPath(pagePath, link) {
  const origin = new URL(pagePath, 'http://linkgate.local');
  const resolved = new URL(link, origin);
  if (resolved.origin !== 'http://linkgate.local') return null;
  return resolved.pathname;
}

/** True when a dist-relative path points at a file or a directory index in dist/. */
export function distRelExists(distDir, rel) {
  if (separate.some((p) => rel === p || rel.startsWith(p))) return true;
  const target = join(distDir, rel);
  if (existsSync(target) && (statSync(target).isFile() || existsSync(join(target, 'index.html')))) return true;
  const trimmed = rel.replace(/\/$/, '');
  if (trimmed !== rel || !/\.[a-z0-9]+$/i.test(trimmed)) {
    return existsSync(join(distDir, trimmed, 'index.html'));
  }
  return false;
}

export function collectLinkProblems(distDir, basePath) {
  const problems = [];
  let checked = 0;
  for (const file of walk(distDir)) {
    const html = readFileSync(file, 'utf8');
    const pagePath = distFileToPagePath(file, distDir, basePath);
    for (const m of html.matchAll(/\s(?:href|src)="([^"#?]*)(?:[#?][^"]*)?"/g)) {
      const link = m[1];
      if (shouldSkipLinkTarget(link)) continue;
      let sitePath;
      let rel;
      if (link.startsWith('/') && !link.startsWith('//')) {
        if (!link.startsWith(basePath)) {
          problems.push(`${file}: ${link} skips the base ${basePath}`);
          continue;
        }
        sitePath = link;
        rel = link.slice(basePath.length);
      } else {
        sitePath = resolveInternalPath(pagePath, link);
        if (!sitePath) continue;
        if (!sitePath.startsWith(basePath)) {
          problems.push(`${file}: ${link} skips the base ${basePath}`);
          continue;
        }
        rel = sitePath.slice(basePath.length);
      }
      checked++;
      if (!distRelExists(distDir, rel)) problems.push(`${file}: ${link} not found in dist`);
    }
  }
  return { problems, checked };
}

export function runLinkGate() {
  const { problems, checked } = collectLinkProblems(dist, base);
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

function withLinkFixture(build, fn) {
  const root = mkdtempSync(join(tmpdir(), 'linkgate-'));
  const distDir = join(root, 'dist');
  try {
    build(distDir);
    fn(distDir);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test('relative_link_on_docs_index_resolves_against_that_page_in_built_site', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'contributing', 'ci'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="contributing/ci/">CI</a>');
      writeFileSync(join(distDir, 'docs', 'contributing', 'ci', 'index.html'), '<p>ci</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('external_mailto_and_fragment_links_still_skip_file_existence_check', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'sample'), { recursive: true });
      writeFileSync(
        join(distDir, 'sample', 'index.html'),
        '<a href="https://example.com/x">x</a> <a href="mailto:a@b.c">m</a> <a href="#here">h</a>',
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('missing_docs_index_card_target_fails_npm_run_test_links_and_names_page_and_link', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="contributing/ci/">CI card</a>');
    },
    (distDir) => {
      const indexHtml = join(distDir, 'docs', 'index.html');
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(indexHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /contributing\/ci\//);
    },
  );
});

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
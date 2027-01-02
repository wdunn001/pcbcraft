// Link gate over the built site. Context: reads every dist/**/*.html, checks each href and src
// that points at the built tree. Literal href/src inside inline code or script bodies is ignored.
// Root-absolute paths must use SITE_BASE; relative paths resolve from the page URL.
// Hrefs that encode a slash (%2F) are reported; other segment decoding still applies.
// External, protocol and fragment-only values are skipped.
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
import {
  astroDocRedirectDistRel,
  astroDocRedirectPublicPath,
  astroDocRedirects,
} from './doc-redirects.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const linkFixtures = join(here, 'fixtures', 'link-gate');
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

/** Maps a built HTML file to the browser URL used when resolving relative links. */
export function distFileToPagePath(file, distDir, basePath) {
  const distRoot = distDir.replace(/\\/g, '/').replace(/\/$/, '');
  const html = file.replace(/\\/g, '/');
  const prefix = `${distRoot}/`;
  if (!html.startsWith(prefix)) throw new Error('html file is not under dist');
  let rel = html.slice(prefix.length);
  if (rel === 'index.html') rel = '';
  else if (rel.endsWith('/index.html')) rel = rel.slice(0, -'index.html'.length);
  else if (rel && !rel.endsWith('/') && !rel.endsWith('.html')) rel = `${rel}/`;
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

/** True when the link path still contains an encoded slash (%2F or %2f). */
export function linkPathEncodesSlash(link) {
  const path = link.split(/[#?]/, 1)[0];
  return /%2[fF]/.test(path);
}

/** Decodes percent-encoding in each pathname segment for filesystem lookup. */
export function decodePathnameSegments(pathname) {
  const parts = pathname.split('/');
  return parts.map((seg) => (seg === '' ? seg : decodeURIComponent(seg))).join('/');
}

/** Returns a decoded pathname, or null when percent-encoding is invalid. */
export function tryDecodePathname(pathname) {
  try {
    return decodePathnameSegments(pathname);
  } catch {
    return null;
  }
}

/** Collapses `.` and `..` in a decoded pathname; flags `..` past the site root. */
export function normalizePathname(pathname) {
  const preserveTrailingSlash =
    pathname.endsWith('/') || pathname.endsWith('/.') || pathname.endsWith('/..');
  const stack = [];
  for (const seg of pathname.split('/')) {
    if (seg === '' || seg === '.') continue;
    if (seg === '..') {
      if (stack.length === 0) return { escaped: true };
      stack.pop();
    } else {
      stack.push(seg);
    }
  }
  if (stack.length === 0) return { escaped: false, pathname: '/' };
  let normalized = `/${stack.join('/')}`;
  if (preserveTrailingSlash) normalized += '/';
  return { escaped: false, pathname: normalized };
}

/** Maps a normalised site pathname under basePath to a dist-relative path. */
export function sitePathToDistRel(sitePath, basePath) {
  if (basePath === '/') return sitePath === '/' ? '' : sitePath.slice(1);
  return sitePath.slice(basePath.length);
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

const LINK_ATTR_RE = /\s(?:href|src)="([^"#?]*)(?:[#?][^"]*)?"/g;

/** Index of the `>` that closes an HTML open tag, ignoring `>` inside quoted attribute values. */
function indexOfOpenTagEnd(s, tagStart) {
  let quote = null;
  for (let i = tagStart + 1; i < s.length; i++) {
    const ch = s[i];
    if (quote) {
      if (ch === quote) quote = null;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '>') {
      return i;
    }
  }
  return -1;
}

/** Keeps only HTML tag tokens in a fragment (drops text nodes between tags). */
function tagTokensOnly(fragment) {
  const parts = [];
  let pos = 0;
  while (pos < fragment.length) {
    const lt = fragment.indexOf('<', pos);
    if (lt < 0) break;
    const end = indexOfOpenTagEnd(fragment, lt);
    if (end < 0) break;
    parts.push(fragment.slice(lt, end + 1));
    pos = end + 1;
  }
  return parts.join('');
}

export function replaceTagRegions(html, tagName, transform) {
  const openRe = new RegExp(`<${tagName}\\b`, 'gi');
  let out = '';
  let cursor = 0;
  let m;
  while ((m = openRe.exec(html)) !== null) {
    const start = m.index;
    out += html.slice(cursor, start);
    const openEnd = indexOfOpenTagEnd(html, start);
    if (openEnd < 0) {
      out += html.slice(start, start + m[0].length);
      cursor = start + m[0].length;
      openRe.lastIndex = cursor;
      continue;
    }
    const closeRe = new RegExp(`</${tagName}\\s*>`, 'gi');
    closeRe.lastIndex = openEnd + 1;
    const closeM = closeRe.exec(html);
    if (!closeM) {
      out += html.slice(start, openEnd + 1);
      cursor = openEnd + 1;
      openRe.lastIndex = cursor;
      continue;
    }
    const end = closeM.index + closeM[0].length;
    out += transform(html.slice(start, end));
    cursor = end;
    openRe.lastIndex = end;
  }
  out += html.slice(cursor);
  return out;
}

/** HTML with script bodies removed and inline code text stripped so literal href/src examples are skipped. */
export function htmlForLinkScan(html) {
  let scan = html;
  scan = replaceTagRegions(scan, 'script', (block) => {
    const openEnd = indexOfOpenTagEnd(block, 0);
    if (openEnd < 0) return block;
    return `${block.slice(0, openEnd + 1)}</script>`;
  });
  scan = replaceTagRegions(scan, 'code', (block) => tagTokensOnly(block));
  return scan;
}

/** Broken internal href/src in dist HTML. `prepareHtml` defaults to script-and-code stripping for the scan. */
export function collectLinkProblems(distDir, basePath, prepareHtml = htmlForLinkScan) {
  const problems = [];
  let checked = 0;
  for (const file of walk(distDir)) {
    const html = prepareHtml(readFileSync(file, 'utf8'));
    const pagePath = distFileToPagePath(file, distDir, basePath);
    for (const m of html.matchAll(LINK_ATTR_RE)) {
      const link = m[1];
      if (shouldSkipLinkTarget(link)) continue;
      let sitePath;
      if (link.startsWith('/') && !link.startsWith('//')) {
        if (!link.startsWith(basePath)) {
          problems.push(`${file}: ${link} skips the base ${basePath}`);
          continue;
        }
        sitePath = link;
      } else {
        sitePath = resolveInternalPath(pagePath, link);
        if (!sitePath) continue;
        if (!sitePath.startsWith(basePath)) {
          problems.push(`${file}: ${link} skips the base ${basePath}`);
          continue;
        }
      }
      if (linkPathEncodesSlash(link)) {
        problems.push(`${file}: ${link} encodes a slash in the path`);
        continue;
      }
      const decodedPath = tryDecodePathname(sitePath);
      if (decodedPath === null) {
        problems.push(`${file}: ${link} has invalid percent-encoding`);
        continue;
      }
      const normalized = normalizePathname(decodedPath);
      if (normalized.escaped) {
        problems.push(`${file}: ${link} resolves outside the built site`);
        continue;
      }
      sitePath = normalized.pathname;
      if (!sitePath.startsWith(basePath)) {
        problems.push(`${file}: ${link} skips the base ${basePath}`);
        continue;
      }
      const rel = sitePathToDistRel(sitePath, basePath);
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

function distPageFromRedirectSource(sourceKey) {
  return join(dist, astroDocRedirectDistRel(base, sourceKey));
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

test('relative_link_in_foo_html_resolves_like_from_foo_html_root_base', () => {
  const distDir = join(tmpdir(), 'linkgate-map');
  assert.equal(distFileToPagePath(join(distDir, 'foo.html'), distDir, '/'), '/foo.html');
  assert.equal(resolveInternalPath('/foo.html', 'bar.html'), '/bar.html');
  assert.equal(resolveInternalPath('/foo.html', 'dir/baz.html'), '/dir/baz.html');
});

test('relative_link_in_foo_html_resolves_like_from_foo_html_non_root_base', () => {
  const distDir = join(tmpdir(), 'linkgate-map');
  const basePath = '/pcbcraft/';
  assert.equal(distFileToPagePath(join(distDir, 'foo.html'), distDir, basePath), '/pcbcraft/foo.html');
  assert.equal(resolveInternalPath('/pcbcraft/foo.html', 'bar.html'), '/pcbcraft/bar.html');
});

function withNonIndexPageFixture(fn, basePath) {
  withLinkFixture((distDir) => {
    mkdirSync(distDir, { recursive: true });
    writeFileSync(join(distDir, 'foo.html'), '<a href="bar.html">ok</a>');
    writeFileSync(join(distDir, 'bar.html'), '<p>bar</p>');
  }, (distDir) => fn(distDir, basePath));
}

test('relative_link_to_existing_file_on_non_index_page_passes_both_bases', () => {
  for (const basePath of ['/', '/pcbcraft/']) {
    withNonIndexPageFixture((distDir, base) => {
      const { problems } = collectLinkProblems(distDir, base);
      assert.deepEqual(problems, [], basePath);
    }, basePath);
  }
});

test('relative_link_to_missing_file_on_non_index_page_fails_both_bases', () => {
  for (const basePath of ['/', '/pcbcraft/']) {
    withLinkFixture(
      (distDir) => {
        mkdirSync(join(distDir, 'foo'), { recursive: true });
        writeFileSync(join(distDir, 'foo.html'), '<a href="missing.html">bad</a>');
        writeFileSync(join(distDir, 'foo', 'missing.html'), '<p>decoy</p>');
      },
      (distDir) => {
        const { problems } = collectLinkProblems(distDir, basePath);
        assert.equal(problems.length, 1, basePath);
        assert.match(problems[0], /missing\.html/);
      },
    );
  }
});

test('relative_links_in_index_html_still_resolve_as_before', () => {
  const distDir = join(tmpdir(), 'linkgate-map');
  assert.equal(distFileToPagePath(join(distDir, 'docs', 'index.html'), distDir, '/'), '/docs/');
  assert.equal(distFileToPagePath(join(distDir, 'index.html'), distDir, '/'), '/');
  withLinkFixture(
    (d) => {
      mkdirSync(join(d, 'docs', 'child'), { recursive: true });
      writeFileSync(join(d, 'docs', 'index.html'), '<a href="child/">Child</a>');
      writeFileSync(join(d, 'docs', 'child', 'index.html'), '<p>c</p>');
    },
    (d) => {
      assert.deepEqual(collectLinkProblems(d, '/').problems, []);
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

test('inline_code_literal_href_and_src_are_ignored', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'x'), { recursive: true });
      writeFileSync(join(distDir, 'x', 'index.html'), readFileSync(join(linkFixtures, 'inline-code.html'), 'utf8'));
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('href_sample_in_script_body_fixture_has_leading_whitespace', () => {
  const raw = readFileSync(join(linkFixtures, 'script-body.html'), 'utf8');
  assert.match(raw, /'\s+href="still-ignored\/"/);
});

test('script_body_removal_off_reports_still_ignored_and_also_ignored_js', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), readFileSync(join(linkFixtures, 'script-body.html'), 'utf8'));
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/', (html) => html);
      assert.equal(problems.length, 2);
      const joined = problems.join('\n');
      assert.match(joined, /still-ignored\//);
      assert.match(joined, /also-ignored\.js/);
    },
  );
});

test('script_body_removal_on_ignores_href_and_src_in_script_body', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), readFileSync(join(linkFixtures, 'script-body.html'), 'utf8'));
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

const unterminatedScriptOpener = '<script <!-- "';

test('unterminated_match_is_skipped_and_scanning_continues', () => {
  const html = `${unterminatedScriptOpener}\n<script>masked</script>\ntail`;
  const marked = replaceTagRegions(html, 'script', (block) => `[${block}]`);
  assert.match(marked, /\[<script>masked<\/script>\]/);
  assert.match(marked, /tail$/);
});

test('literal_href_inside_following_script_is_not_reported', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(
        join(distDir, 'index.html'),
        `${unterminatedScriptOpener}\n<script>var x = 'href="not-a-link"';</script>`,
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('broken_link_after_unterminated_match_is_still_reported', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(
        join(distDir, 'index.html'),
        `${unterminatedScriptOpener}\n<script>noop</script>\n<a href="gone-page/">bad</a>`,
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], /gone-page\//);
    },
  );
});

test('skipping_unterminated_match_does_not_duplicate_or_lose_content', () => {
  const html = `head${unterminatedScriptOpener}mid<script>body</script>tail`;
  assert.equal(
    replaceTagRegions(html, 'script', (block) => block),
    html,
  );
});

test('broken_href_inside_code_element_is_still_reported', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(
        join(distDir, 'index.html'),
        readFileSync(join(linkFixtures, 'code-real-anchor.html'), 'utf8'),
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], /missing-inside-code\//);
    },
  );
});

test('script_tag_src_attribute_is_still_checked', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), '<script src="absent.js"></script>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], /absent\.js/);
    },
  );
});

test('broken_script_src_is_reported_when_earlier_quoted_attribute_contains_gt', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(
        join(distDir, 'index.html'),
        '<script data-tip="use > here" src="absent-after-gt.js"></script>',
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], /absent-after-gt\.js/);
    },
  );
});

test('broken_href_on_anchor_inside_code_is_reported_when_earlier_quoted_attribute_contains_gt', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(
        join(distDir, 'index.html'),
        '<p><code><a title="x > y" href="missing-after-gt/">link</a></code></p>',
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], /missing-after-gt\//);
    },
  );
});

test('literal_href_and_src_in_script_bodies_and_inline_code_still_ignored', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'ok.js'), '');
      writeFileSync(
        join(distDir, 'index.html'),
        [
          readFileSync(join(linkFixtures, 'inline-code.html'), 'utf8'),
          readFileSync(join(linkFixtures, 'script-body.html'), 'utf8'),
          '<script data-note="a > b" src="ok.js">const x = \'href="fake.js"\';</script>',
        ].join('\n'),
      );
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('real_element_href_and_src_are_still_checked', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'good'), { recursive: true });
      writeFileSync(join(distDir, 'good', 'index.html'), '<p>target</p>');
      writeFileSync(join(distDir, 'good.png'), '');
      writeFileSync(join(distDir, 'good.js'), '');
      writeFileSync(
        join(distDir, 'index.html'),
        readFileSync(join(linkFixtures, 'real-and-script-src.html'), 'utf8'),
      );
    },
    (distDir) => {
      const { problems, checked } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
      assert.equal(checked, 3);
    },
  );
});

test('fixtures_cover_inline_code_script_body_and_real_attributes', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'good'), { recursive: true });
      writeFileSync(join(distDir, 'good', 'index.html'), '<p>target</p>');
      writeFileSync(join(distDir, 'good.png'), '');
      writeFileSync(join(distDir, 'good.js'), '');
      writeFileSync(
        join(distDir, 'index.html'),
        [
          readFileSync(join(linkFixtures, 'inline-code.html'), 'utf8'),
          readFileSync(join(linkFixtures, 'script-body.html'), 'utf8'),
          readFileSync(join(linkFixtures, 'real-and-script-src.html'), 'utf8'),
        ].join('\n'),
      );
    },
    (distDir) => {
      const { problems, checked } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
      assert.equal(checked, 3);
    },
  );
});

test('relative_link_with_space_in_filename_passes', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="has space.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'has space.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('relative_link_with_non_ascii_filename_passes', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="caf\u00e9.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'caf\u00e9.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('encoded_slash_in_relative_link_is_reported_with_page_and_link', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'a'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="a%2Fb.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'a', 'b.html'), '<p>decoy</p>');
    },
    (distDir) => {
      const indexHtml = join(distDir, 'docs', 'index.html');
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(indexHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /a%2Fb\.html/);
      assert.match(problems[0], /encodes a slash/);
    },
  );
});

test('encoded_slash_lowercase_in_relative_link_is_reported_with_page_and_link', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'a'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="a%2fb.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'a', 'b.html'), '<p>decoy</p>');
    },
    (distDir) => {
      const indexHtml = join(distDir, 'docs', 'index.html');
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(indexHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /a%2fb\.html/);
      assert.match(problems[0], /encodes a slash/);
    },
  );
});

test('encoded_slash_in_root_absolute_link_is_reported_with_page_and_link', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'a'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/docs/a%2Fb.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'a', 'b.html'), '<p>decoy</p>');
    },
    (distDir) => {
      const indexHtml = join(distDir, 'docs', 'index.html');
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(indexHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /\/docs\/a%2Fb\.html/);
      assert.match(problems[0], /encodes a slash/);
    },
  );
});

test('percent_twenty_in_path_still_passes_when_target_file_exists', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="has%20space.html">x</a>');
      writeFileSync(join(distDir, 'docs', 'has space.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

test('encoded_root_absolute_link_to_existing_file_passes', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'assets'), { recursive: true });
      writeFileSync(join(distDir, 'assets', 'index.html'), '<a href="/assets/has%20space.html">x</a>');
      writeFileSync(join(distDir, 'assets', 'has space.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
    },
  );
});

function withOutsideDistTarget(buildPage, basePath, assertProblems) {
  withLinkFixture(
    (distDir) => {
      writeFileSync(join(dirname(distDir), 'outside.html'), '<p>outside</p>');
      buildPage(distDir);
    },
    (distDir) => assertProblems(distDir, basePath),
  );
}

function expectTraversalRejected(distDir, basePath, hrefFragment) {
  const { problems } = collectLinkProblems(distDir, basePath);
  assert.equal(problems.length, 1, basePath);
  assert.match(problems[0], /resolves outside the built site/);
  if (hrefFragment) assert.match(problems[0], hrefFragment);
}

test('reports_root_absolute_dotdot_that_leaves_dist_when_target_exists_on_disk', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/../outside.html">x</a>');
    },
    '/',
    (distDir) => expectTraversalRejected(distDir, '/', /\/\.\.\/outside\.html/),
  );
});

test('reports_percent_encoded_dotdot_that_leaves_dist_when_target_exists_on_disk', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/docs/%2E%2E/%2E%2E/outside.html">x</a>');
    },
    '/',
    (distDir) => expectTraversalRejected(distDir, '/', /%2E%2E/),
  );
});

test('resolves_dot_segments_before_base_check_and_file_lookup', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'child'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/docs/../docs/child/">child</a>');
      writeFileSync(join(distDir, 'docs', 'child', 'index.html'), '<p>ok</p>');
    },
    (distDir) => {
      assert.deepEqual(collectLinkProblems(distDir, '/').problems, []);
    },
  );
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs', 'child'), { recursive: true });
      writeFileSync(
        join(distDir, 'docs', 'index.html'),
        '<a href="/pcbcraft/docs/../docs/child/">child</a>',
      );
      writeFileSync(join(distDir, 'docs', 'child', 'index.html'), '<p>ok</p>');
    },
    (distDir) => {
      assert.deepEqual(collectLinkProblems(distDir, '/pcbcraft/').problems, []);
    },
  );
});

test('demo_directory_link_passes_without_a_dist_copy', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), '<a href="/demo/">demo</a>');
    },
    (distDir) => {
      assert.deepEqual(collectLinkProblems(distDir, '/').problems, []);
    },
  );
});

test('non_root_base_passes_encoded_relative_link_to_existing_file', () => {
  const basePath = '/pcbcraft/';
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'foo.html'), '<a href="has%20space.html">x</a>');
      writeFileSync(join(distDir, 'has space.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, basePath);
      assert.deepEqual(problems, []);
    },
  );
});

test('site_home_link_passes_with_non_root_base', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'index.html'), '<p>home</p>');
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/pcbcraft/">home</a>');
    },
    (distDir) => {
      assert.deepEqual(collectLinkProblems(distDir, '/pcbcraft/').problems, []);
    },
  );
});

test('non_root_base_passes_encoded_root_absolute_link_to_existing_file', () => {
  const basePath = '/pcbcraft/';
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'assets'), { recursive: true });
      writeFileSync(join(distDir, 'assets', 'index.html'), '<a href="/pcbcraft/assets/has%20space.html">x</a>');
      writeFileSync(join(distDir, 'assets', 'has space.html'), '<p>ok</p>');
    },
    (distDir) => {
      const { problems } = collectLinkProblems(distDir, basePath);
      assert.deepEqual(problems, []);
    },
  );
});

test('rejects_traversal_with_site_base_slash_and_literal_dotdot', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), '<a href="/../../outside.html">x</a>');
    },
    '/',
    (distDir) => expectTraversalRejected(distDir, '/'),
  );
});

test('rejects_traversal_with_site_base_slash_and_percent_encoded_dotdot', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'index.html'), '<a href="/%2E%2E/%2E%2E/outside.html">x</a>');
    },
    '/',
    (distDir) => expectTraversalRejected(distDir, '/'),
  );
});

test('rejects_traversal_with_non_root_base_and_literal_dotdot', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(join(distDir, 'pcbcraft', 'docs'), { recursive: true });
      writeFileSync(
        join(distDir, 'pcbcraft', 'docs', 'index.html'),
        '<a href="/pcbcraft/docs/../../../outside.html">x</a>',
      );
    },
    '/pcbcraft/',
    (distDir) => expectTraversalRejected(distDir, '/pcbcraft/'),
  );
});

test('rejects_traversal_with_non_root_base_and_percent_encoded_dotdot', () => {
  withOutsideDistTarget(
    (distDir) => {
      mkdirSync(join(distDir, 'pcbcraft', 'docs'), { recursive: true });
      writeFileSync(
        join(distDir, 'pcbcraft', 'docs', 'index.html'),
        '<a href="/pcbcraft/%2E%2E/%2E%2E/%2E%2E/outside.html">x</a>',
      );
    },
    '/pcbcraft/',
    (distDir) => expectTraversalRejected(distDir, '/pcbcraft/'),
  );
});

test('non_root_base_reports_encoded_link_to_missing_file', () => {
  const basePath = '/pcbcraft/';
  withLinkFixture(
    (distDir) => {
      mkdirSync(distDir, { recursive: true });
      writeFileSync(join(distDir, 'foo.html'), '<a href="missing%20page.html">bad</a>');
    },
    (distDir) => {
      const fooHtml = join(distDir, 'foo.html');
      const { problems } = collectLinkProblems(distDir, basePath);
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(fooHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /missing%20page\.html/);
      assert.match(problems[0], /not found in dist/);
    },
  );
});

test('malformed_percent_sequence_reports_problem_without_crashing', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(join(distDir, 'docs', 'index.html'), '<a href="/docs/bad%ZZ.html">x</a>');
    },
    (distDir) => {
      const indexHtml = join(distDir, 'docs', 'index.html');
      const { problems } = collectLinkProblems(distDir, '/');
      assert.equal(problems.length, 1);
      assert.match(problems[0], new RegExp(indexHtml.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
      assert.match(problems[0], /invalid percent-encoding/);
      assert.match(problems[0], /bad%ZZ\.html/);
    },
  );
});

function collectLinkProblemsFunctionSource() {
  const src = readFileSync(fileURLToPath(import.meta.url), 'utf8');
  const open = src.indexOf('export function collectLinkProblems');
  assert.ok(open >= 0, 'collectLinkProblems export');
  const brace = src.indexOf('{', open);
  let depth = 0;
  for (let i = brace; i < src.length; i++) {
    if (src[i] === '{') depth++;
    else if (src[i] === '}') {
      depth--;
      if (depth === 0) return src.slice(open, i + 1);
    }
  }
  throw new Error('collectLinkProblems body not found');
}

test('dead_rel_assignments_are_gone_in_collect_link_problems', () => {
  const body = collectLinkProblemsFunctionSource();
  assert.doesNotMatch(body, /\brel\s*=\s*link\.slice\(/);
  assert.doesNotMatch(body, /\brel\s*=\s*sitePath\.slice\(/);
});

test('rel_is_declared_where_decoded_path_is_sliced', () => {
  const body = collectLinkProblemsFunctionSource();
  const relDecls = [...body.matchAll(/\b(?:const|let)\s+rel\s*=/g)];
  assert.equal(relDecls.length, 1);
  assert.match(body, /\bconst\s+rel\s*=\s*sitePathToDistRel\(sitePath,\s*basePath\)/);
});

test('link_check_tests_still_pass_after_refactor', () => {
  withLinkFixture(
    (distDir) => {
      mkdirSync(join(distDir, 'docs'), { recursive: true });
      writeFileSync(
        join(distDir, 'docs', 'index.html'),
        '<a href="/docs/has%20space.html">abs</a> <a href="caf\u00e9.html">rel</a>',
      );
      writeFileSync(join(distDir, 'docs', 'has space.html'), '<p>abs</p>');
      writeFileSync(join(distDir, 'docs', 'caf\u00e9.html'), '<p>rel</p>');
    },
    (distDir) => {
      const { problems, checked } = collectLinkProblems(distDir, '/');
      assert.deepEqual(problems, []);
      assert.equal(checked, 2);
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
  for (const [sourceKey, to] of Object.entries(redirects)) {
    const from = astroDocRedirectPublicPath(base, sourceKey);
    const source = distPageFromRedirectSource(sourceKey);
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
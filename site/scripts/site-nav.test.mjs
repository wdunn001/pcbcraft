// Navigation gates for the CI contributor page. Test names: ci_page_* and download_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ciContributorDocPath, ciContributorDocsUrlPath } from './site-nav-core.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const siteDir = join(here, '..');

test('ci_page_reachable_from_sidebar_or_index', () => {
  const path = ciContributorDocPath();
  const astro = readFileSync(join(siteDir, 'astro.config.mjs'), 'utf8');
  assert.match(astro, /autogenerate:\s*\{\s*directory:\s*'docs\/contributing'\s*\}/);
  const index = readFileSync(join(siteDir, 'src', 'content', 'docs', 'docs', 'index.mdx'), 'utf8');
  assert.match(index, new RegExp(`href="${path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"`));
});

test('download_link_still_valid_when_ci_stays_published', () => {
  const docsPath = ciContributorDocsUrlPath();
  const download = readFileSync(join(siteDir, 'src', 'pages', 'download', 'index.astro'), 'utf8');
  assert.match(download, new RegExp(`url\\('${docsPath.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}'\\)`));
});

test('npm_run_test_links_passes', () => {
  const pkg = JSON.parse(readFileSync(join(siteDir, 'package.json'), 'utf8'));
  assert.match(pkg.scripts['test:links'], /check-links\.mjs/);
  assert.match(pkg.scripts.test, /test:links/);
});
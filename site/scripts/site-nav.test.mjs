// Navigation gates for the CI contributor page. Test names: ci_page_*, download_*, package_json_wires_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ciContributorDocPath, ciContributorDocsUrlPath } from './site-nav-core.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const siteDir = join(here, '..');
const selfPath = join(here, 'site-nav.test.mjs');

function siteNavTestNames() {
  const source = readFileSync(selfPath, 'utf8');
  return [...source.matchAll(/test\('([^']+)'/g)].map((match) => match[1]);
}

function testNameClaimsLinkGatePasses(name) {
  if (name === 'npm_run_test_links_passes') {
    return true;
  }
  return /passes/.test(name) && /test_links|link_gate|check_links/.test(name);
}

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

test('package_json_wires_test_links_scripts', () => {
  const pkg = JSON.parse(readFileSync(join(siteDir, 'package.json'), 'utf8'));
  assert.match(pkg.scripts['test:links'], /check-links\.mjs/);
  assert.match(pkg.scripts.test, /test:links/);
});

test('npm_run_test_links_is_removed_or_renamed_for_script_wiring_only', () => {
  const source = readFileSync(selfPath, 'utf8');
  assert.doesNotMatch(source, /test\('npm_run_test_links_passes'/);
  assert.ok(siteNavTestNames().includes('package_json_wires_test_links_scripts'));
});

test('no_test_name_claims_link_gate_passes_without_running_it', () => {
  for (const name of siteNavTestNames()) {
    assert.ok(
      !testNameClaimsLinkGatePasses(name),
      `test name implies the link gate passes without running it: ${name}`,
    );
  }
});
// Gate: synced website doc pages that are not committed must be ignored by git.
// Test names: every_untracked_synced_doc_page_is_gitignored,
// no_user_guide_markdown_is_tracked_in_git.
// Run: `npm run test:docs-map`. Same check runs in CI before the site build.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { guideOutSections, listSyncedOutputRels } from './sync-docs.mjs';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

function isTracked(rel) {
  try {
    execSync(`git -C "${repoRoot}" ls-files --error-unmatch -- "${rel}"`, { stdio: 'pipe' });
    return true;
  } catch {
    return false;
  }
}

function isIgnored(rel) {
  try {
    execSync(`git -C "${repoRoot}" check-ignore -q -- "${rel}"`, { stdio: 'pipe' });
    return true;
  } catch {
    return false;
  }
}

test('every_untracked_synced_doc_page_is_gitignored', () => {
  const problems = [];
  for (const rel of listSyncedOutputRels()) {
    if (isTracked(rel) || isIgnored(rel)) continue;
    problems.push(
      `${rel} is written by sync:docs but is neither tracked nor listed in .gitignore`,
    );
  }
  assert.deepEqual(problems, []);
});

test('no_user_guide_markdown_is_tracked_in_git', () => {
  const problems = [];
  for (const section of guideOutSections) {
    let listed = '';
    try {
      listed = execSync(`git -C "${repoRoot}" ls-files -- "site/src/content/docs/docs/${section}/"`, {
        encoding: 'utf8',
      });
    } catch {
      continue;
    }
    for (const rel of listed.trim().split('\n').filter(Boolean)) {
      if (!rel.endsWith('.md')) continue;
      problems.push(`${rel} is tracked; sync publishes it from docs/guide/en/`);
    }
  }
  assert.deepEqual(problems, []);
});

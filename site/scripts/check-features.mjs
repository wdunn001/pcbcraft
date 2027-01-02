// Gate for src/data/features.yaml. Test name: every_feature_has_evidence.
// Run: `npm run test:features`. Same rules the build applies (src/lib/features-core.js).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import {
  DESIGN_CHANGE_CLAIM,
  browserStoryProvesDesignChange,
  featureId,
  parseFeatures,
  scanTests,
} from '../src/lib/features-core.js';
import { badgeLabelsForFeature, featureForStatusBadge, loadStatusData } from '../src/lib/status-core.js';

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const yaml = readFileSync(here('../src/data/features.yaml'), 'utf8');
const opts = { dataDir: here('../src/data/'), repoRoot: here('../../') };

test('every_feature_has_evidence', () => {
  assert.ok(parseFeatures(yaml, opts).length > 0);
});

test('every_feature_lists_issues', () => {
  const list = parseFeatures(yaml, opts);
  const bare = list.filter((e) => !Array.isArray(e.issues) || e.issues.length === 0).map((e) => e.name);
  assert.deepEqual(bare, [], `features missing issues: ${bare.join(', ')}`);
});

test('a_feature_without_evidence_fails_the_build', () => {
  const bad = `- {area: schematic, name: X, summary: Y, status: browser, evidence: []}\n`;
  assert.throws(() => parseFeatures(bad, opts), /no evidence/);
});

test('a_feature_that_names_another_tool_fails', () => {
  const bad = yaml + `- {area: schematic, name: Import from KiCad, summary: Y, status: browser, evidence: ["test:x"]}\n`;
  assert.throws(() => parseFeatures(bad, opts), /names another tool/);
});

const eachControlInTurn = /\b(each|every)\s+control\s+in\s+turn\b/i;

test('guided_tours_summary_matches_spotlight_story_scope', () => {
  const list = parseFeatures(yaml, opts);
  const entry = list.find((e) => e.area === 'access' && e.name === 'Guided tours');
  assert.ok(entry, 'Guided tours entry should exist');
  assert.doesNotMatch(
    entry.summary,
    eachControlInTurn,
    'one spotlight story does not prove every step highlights a control',
  );
  assert.doesNotMatch(
    entry.summary,
    /step target/i,
    'public copy should not use tour step internals',
  );
  assert.match(
    entry.summary,
    /highlight the control it describes/i,
    'the card should be described in user-facing terms',
  );
});

test('guided_tours_summary_rejects_every_control_in_turn', () => {
  const summary = 'A tour steps through every control in turn.';
  assert.match(summary, eachControlInTurn);
  assert.throws(() => {
    assert.doesNotMatch(
      summary,
      eachControlInTurn,
      'one spotlight story does not prove every step highlights a control',
    );
  }, /one spotlight story/);
});

test('design_change_claim_regex_covers_browser_summary_wordings', () => {
  for (const phrase of [
    'change the design',
    'change your design',
    'edit the board',
    'edit your board',
  ]) {
    assert.match(`Ask it to ${phrase}.`, DESIGN_CHANGE_CLAIM);
  }
  assert.doesNotMatch('Opens the board read-only in the browser.', DESIGN_CHANGE_CLAIM);
});

const guidedTourFeature = (summary) => `- area: access
  name: Guided tours
  summary: ${summary}
  status: available
  evidence: [test:a_newcomer_opens_help_tours_and_sees_every_tour_listed, test:a_newcomer_follows_a_tour_card_with_a_spotlight_and_leaves_it_with_skip, test:a_newcomer_steps_through_a_tour_by_keyboard_only, test:a_newcomer_skips_a_tour_and_resumes_it_from_help]
`;

for (const summary of [
  'Highlights each control in turn while you step.',
  'Highlights every control in turn while you step.',
]) {
  test(`guided_tours_summary_rejects_overclaim: ${summary}`, () => {
    assert.throws(
      () => parseFeatures(guidedTourFeature(summary), opts),
      /each control in turn/,
    );
  });
}

const designClaimWithoutBrowserStory = (summary) => `- area: assistant
  name: Assistant panel
  summary: ${summary}
  status: browser
  evidence: [test:a_newcomer_asks_the_assistant_to_add_a_resistor]
`;

for (const summary of [
  'Ask it to change the design.',
  'Ask it to change your design.',
  'You can edit the board here.',
  'You can edit your board here.',
]) {
  test(`browser_status_rejects_design_claim_without_a_browser_story: ${summary}`, () => {
    assert.throws(
      () => parseFeatures(designClaimWithoutBrowserStory(summary), opts),
      /design changes without a browser story/,
    );
  });
}

test('browser_status_cannot_claim_design_changes_without_a_browser_story', () => {
  const bad = `- area: assistant
  name: Assistant panel
  summary: Ask it to change the design.
  status: browser
  evidence: [test:a_newcomer_asks_the_assistant_to_add_a_resistor, test:a_newcomer_adds_a_key_and_the_assistant_answers_in_the_browser]
`;
  assert.throws(() => parseFeatures(bad, opts), /design changes without a browser story/);
});

test('browser_design_claim_evidence_must_live_in_a_browser_story_file', () => {
  const tests = scanTests(opts.repoRoot);
  assert.equal(
    browserStoryProvesDesignChange(tests.get('a_newcomer_asks_the_assistant_to_add_a_resistor')),
    false,
    'desktop assistant stories are not browser evidence',
  );
  assert.equal(
    browserStoryProvesDesignChange(tests.get('a_newcomer_adds_a_key_and_the_assistant_answers_in_the_browser')),
    false,
    'connecting a model is not a design edit',
  );
  assert.equal(
    browserStoryProvesDesignChange(tests.get('a_newcomer_reloads_the_browser_page_and_finds_the_edit')),
    true,
  );
  assert.equal(
    browserStoryProvesDesignChange(
      tests.get('the_desktop_build_does_not_write_a_project_copy_into_page_storage'),
    ),
    false,
    'desktop app_in(false) tests must not pass as browser design evidence',
  );
});

test('browser_status_accepts_design_claim_when_evidence_is_a_browser_edit_story', () => {
  const ok = yaml + `- area: browser
  name: Demo
  summary: You can change your design here.
  status: browser
  issues: [2002]
  evidence: [test:a_newcomer_reloads_the_browser_page_and_finds_the_edit]
`;
  assert.doesNotThrow(() => parseFeatures(ok, opts));
});

test('edits_survive_a_reload_summary_matches_recovery_behavior', () => {
  const list = parseFeatures(yaml, opts);
  const entry = list.find((e) => e.area === 'browser' && e.name === 'Edits survive a reload');
  assert.ok(entry, 'Edits survive a reload entry should exist');
  assert.doesNotMatch(
    entry.summary,
    /opens it again after a reload[^.]*recovery storage is off/i,
    'reopening should not be tied to recovery storage being off',
  );
  const evidence = (entry.evidence ?? []).map(String);
  for (const id of [
    'test:a_newcomer_is_told_when_the_browser_refuses_to_save_recovery_for_a_small_design',
    'test:a_newcomer_is_told_when_recovery_is_off_because_the_design_is_too_large',
  ]) {
    assert.ok(evidence.includes(id), `missing warning evidence ${id}`);
  }
});

test('net_class_decoupling_limit_doc_matches_the_field', () => {
  const text = readFileSync(here('../../docs/page-layouts.md'), 'utf8');
  assert.ok(
    text.includes('Use default button returns it to the project default'),
    'page-layouts should describe the Use default control',
  );
  assert.ok(
    !text.includes('follow the project default shown beside the field'),
    'page-layouts should not say the project default stays beside the field after a class limit is set',
  );
});

test('an_unknown_feature_id_fails_the_build', () => {
  const listed = new Set(parseFeatures(yaml, opts).map(featureId));
  const data = loadStatusData();
  assert.throws(
    () => featureForStatusBadge(data, 'not-a-real-feature-id', listed),
    /unknown feature id/,
  );
});

function librarySectionText() {
  const text = readFileSync(here('../../docs/page-layouts.md'), 'utf8');
  return text.slice(text.indexOf('### Library'), text.indexOf('### Schematic'));
}

test('library_part_3d_doc_matches_the_viewport', () => {
  const library = librarySectionText();
  assert.ok(
    library.includes('view-only gold outline edge') && library.includes('soft ground shadow'),
    'page-layouts Library should say the part 3D viewport has the edge and shadow',
  );
});

test('library_docs_name_top_front_side_and_reset_view', () => {
  const library = librarySectionText();
  for (const label of ['Top view', 'Front', 'Side', 'Reset view']) {
    assert.ok(
      library.includes(label),
      `page-layouts Library should name ${label} on the part 3D preset row`,
    );
  }
});

test('library_docs_do_not_claim_same_presets_as_layout_3d', () => {
  const library = librarySectionText();
  assert.ok(
    !/like Layout 3D/i.test(library),
    'page-layouts Library should not say the part 3D presets work like Layout 3D',
  );
  assert.ok(
    !library.includes('Isometric'),
    'page-layouts Library should not assign Layout Isometric to the part 3D row',
  );
  assert.ok(
    !/\bBottom\b/.test(library),
    'page-layouts Library should not assign Layout Bottom to the part 3D row',
  );
});

test('a_default_value_gets_no_badge', () => {
  const none = { state: null, maturity: null, proof: null };
  assert.deepEqual(badgeLabelsForFeature({ state: 'unlinked', maturity: 'alpha', proof: 'no-test' }), none);
  assert.deepEqual(badgeLabelsForFeature(undefined), none);
  for (const state of ['planned', 'ready', 'in-progress']) {
    assert.equal(badgeLabelsForFeature({ state }).state, null, `a listed feature shows ${state}`);
  }
  assert.deepEqual(badgeLabelsForFeature({ state: 'built', maturity: 'beta', proof: 'tested' }), {
    state: 'Built',
    maturity: 'Beta',
    proof: 'Tested',
  });
});

test('no_entry_fills_in_the_default_maturity', () => {
  const filled = parseFeatures(yaml, opts).filter((e) => e.maturity !== undefined && !['beta', 'stable'].includes(e.maturity));
  assert.deepEqual(filled.map((e) => e.name), [], 'leave maturity out unless the owner set beta or stable');
});

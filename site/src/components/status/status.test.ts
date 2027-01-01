// Status page tests. They read the built HTML so a missing table row or an empty pill fails.
// Context: CI builds the site, then runs `npm run test:status`.
// Rules: wording comes from status-definitions.ts. Timeline numbers come from the snapshot.
// Do not: compare a helper to itself.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  NO_RELEASE_NOTICE,
  OWNER_UNTESTED_MARK,
  STATE_LABELS,
} from '../../data/status-definitions.ts';
import {
  badgePillLabelsOrdered,
  isStale,
  loadStatusData,
  ownerUntestedMark,
  releaseNotice,
  timelinePoints,
} from '../../lib/status-core.js';
import { featureId, parseFeatures } from '../../lib/features-core.js';

const here = dirname(fileURLToPath(import.meta.url));
const siteRoot = join(here, '..', '..', '..');
const builtPage = join(siteRoot, 'dist', 'status', 'index.html');
const builtFeatures = join(siteRoot, 'dist', 'features', 'index.html');
const builtHome = join(siteRoot, 'dist', 'index.html');
const fixtureJson = join(here, 'timeline.fixture.json');
const badgeFixtureJson = join(here, 'badge.fixture.json');

function readBuilt(path: string) {
  assert.ok(existsSync(path), `${path} is missing. Build the site before this test.`);
  return readFileSync(path, 'utf8');
}

function pillTexts(html: string) {
  return [...html.matchAll(/<span\b[^>]*class="[^"]*\bpill\b[^"]*"[^>]*>([^<]*)<\/span>/g)].map(
    (match) => match[1].trim(),
  );
}

function timelineRows(html: string) {
  return [...html.matchAll(/<tr\b[^>]*data-date="([^"]+)"[^>]*data-scope="([^"]+)"[^>]*data-built="([^"]+)"[^>]*>/g)].map(
    (match) => ({
      date: match[1],
      lines_in_scope: Number(match[2]),
      lines_built: Number(match[3]),
    }),
  );
}

function chartPointCount(html: string) {
  const svg = html.match(/<svg\b[^>]*data-points="(\d+)"[^>]*>/);
  if (!svg) return 0;
  return Number(svg[1]);
}

describe('state_pill_has_text_label', () => {
  it('renders every state word in a pill on the built page', () => {
    const html = readBuilt(builtPage);
    const texts = pillTexts(html);
    assert.ok(texts.length > 0, 'the built page has no pills');
    for (const text of texts) {
      assert.ok(text.length > 0, 'a pill has no text label');
    }
    for (const label of Object.values(STATE_LABELS).filter((l) => l !== STATE_LABELS.unlinked)) {
      assert.ok(texts.includes(label), `legend is missing the pill text ${label}`);
    }
  });
});

describe('no_release_shows_the_notice', () => {
  it('says No release yet when the snapshot has no release', () => {
    assert.equal(releaseNotice(null), NO_RELEASE_NOTICE);
    assert.equal(releaseNotice(''), NO_RELEASE_NOTICE);
    assert.equal(releaseNotice('v0.1.0'), 'v0.1.0');
    const html = readBuilt(builtPage);
    const data = loadStatusData();
    if (!data.source.latest_release) {
      assert.ok(html.includes(NO_RELEASE_NOTICE), 'built page is missing No release yet');
    }
  });
});

describe('stale_banner_after_seven_days', () => {
  it('marks a snapshot older than seven days as stale', () => {
    const data = { stale: false, generated_at: '2026-10-29T23:00:00Z' };
    assert.equal(isStale(data, new Date('2026-11-06T23:00:01Z')), true);
    assert.equal(isStale(data, new Date('2026-11-05T22:00:00Z')), false);
    assert.equal(isStale({ stale: true, generated_at: '2026-12-25T00:00:00Z' }, new Date('2026-12-25T01:00:00Z')), true);
  });
});

describe('timeline_table_matches_chart_points', () => {
  it('keeps the built table in step with the snapshot and the chart', () => {
    const html = readBuilt(builtPage);
    const points = timelinePoints(loadStatusData());
    const rows = timelineRows(html);
    assert.equal(rows.length, points.length);
    assert.deepEqual(rows, points);
    assert.equal(chartPointCount(html), points.length);
    if (points.length === 0) {
      assert.ok(html.includes('No points'), 'empty timeline is missing the No points row');
    }
  });

  it('renders fixture points as matching chart and table rows', () => {
    const outDir = join(siteRoot, 'dist-status-fixture');
    rmSync(outDir, { recursive: true, force: true });
    try {
      execFileSync('npx', ['astro', 'build', '--outDir', outDir], {
        cwd: siteRoot,
        env: { ...process.env, SITE_STATUS_JSON: fixtureJson },
        stdio: 'inherit',
      });
      const html = readBuilt(join(outDir, 'status', 'index.html'));
      const points = timelinePoints(JSON.parse(readFileSync(fixtureJson, 'utf8')));
      const rows = timelineRows(html);
      assert.equal(points.length, 2);
      assert.deepEqual(rows, points);
      assert.equal(chartPointCount(html), points.length);
      const scope = html.match(/<polyline\b[^>]*class="[^"]*\bscope\b[^"]*"[^>]*data-count="(\d+)"/);
      const built = html.match(/<polyline\b[^>]*class="[^"]*\bbuilt\b[^"]*"[^>]*data-count="(\d+)"/);
      assert.equal(Number(scope?.[1]), points.length);
      assert.equal(Number(built?.[1]), points.length);
      for (const point of points) {
        assert.ok(html.includes(`>${point.date}<`), `table is missing ${point.date}`);
        assert.ok(html.includes(`>${point.lines_in_scope}<`), `table is missing ${point.lines_in_scope}`);
        assert.ok(html.includes(`>${point.lines_built}<`), `table is missing ${point.lines_built}`);
      }
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  });
});

type StatusFeatureRow = { id: string; state?: string; maturity?: string; proof?: string };

function statusRowHtml(statusHtml: string, id: string) {
  return statusHtml.match(new RegExp(`<tr\\b[^>]*data-feature-id="${id}"[\\s\\S]*?</tr>`));
}

function featureBadgeHtml(html: string, id: string) {
  return html.match(
    new RegExp(`<span\\b[^>]*data-feature-id="${id}"[\\s\\S]*?</span>\\s*</span>`),
  );
}

function pillHtml(label: string) {
  return `<span class="pill tone-mask">${label}</span>`;
}

function statusTableRowFragment(id: string, pillLabels: string[]) {
  const cells = pillLabels.map((label) => `<td>${pillHtml(label)}</td>`).join('');
  return `<tr data-feature-id="${id}"><th scope="row">x</th>${cells}</tr>`;
}

function featuresBadgeFragment(id: string, pillLabels: string[]) {
  return `<span class="status-badge" data-feature-id="${id}">${pillLabels.map(pillHtml).join('')}</span>`;
}

function assertBadgePillsMatchPages(
  statusHtml: string,
  featuresHtml: string,
  feature: StatusFeatureRow,
) {
  const labels = badgePillLabelsOrdered(feature);
  const row = statusRowHtml(statusHtml, feature.id);
  assert.ok(row, `status table is missing feature ${feature.id}`);
  const badge = featureBadgeHtml(featuresHtml, feature.id);
  assert.equal(Boolean(badge), labels.length > 0, `features page badge for ${feature.id}`);
  assert.deepEqual(badge ? pillTexts(badge[0]) : [], labels, `badges for ${feature.id}`);
  assert.deepEqual(pillTexts(row[0]), labels, `status row pills for ${feature.id}`);
}

function buildSiteWithStatusFixture(outDir: string, statusJson: string) {
  rmSync(outDir, { recursive: true, force: true });
  execFileSync('npx', ['astro', 'build', '--outDir', outDir], {
    cwd: siteRoot,
    env: { ...process.env, SITE_STATUS_JSON: statusJson },
    stdio: 'inherit',
  });
}

describe('badge_matches_status_page', () => {
  it('shows the same state and maturity as the status table', () => {
    const statusHtml = readBuilt(builtPage);
    const featuresHtml = readBuilt(builtFeatures);
    const homeHtml = readBuilt(builtHome);
    const data = loadStatusData();
    // The committed snapshot can be older than the list: CD refreshes it before a build.
    // An entry that left the list since then has no card to compare.
    const entries = parseFeatures(readFileSync(join(siteRoot, 'src', 'data', 'features.yaml'), 'utf8'));
    const listed = new Set(entries.map(featureId));
    const onHome = new Set(entries.filter((entry) => entry.key).map(featureId));
    const shared = data.features.filter((feature) => listed.has(feature.id));
    assert.ok(shared.length > 0, 'status.json and features.yaml share no feature');
    for (const feature of shared) {
      assertBadgePillsMatchPages(statusHtml, featuresHtml, feature);
      if (onHome.has(feature.id)) {
        const labels = badgePillLabelsOrdered(feature);
        const homeBadge = featureBadgeHtml(homeHtml, feature.id);
        assert.equal(Boolean(homeBadge), labels.length > 0, `home page badge for ${feature.id}`);
        assert.deepEqual(homeBadge ? pillTexts(homeBadge[0]) : [], labels, `home badges for ${feature.id}`);
      }
    }
  });

  it('badge_matches_status_page_passes_for_fixture_with_state_beta_and_tested_proof', () => {
    const outDir = join(siteRoot, 'dist-badge-fixture');
    try {
      buildSiteWithStatusFixture(outDir, badgeFixtureJson);
      const statusHtml = readBuilt(join(outDir, 'status', 'index.html'));
      const featuresHtml = readBuilt(join(outDir, 'features', 'index.html'));
      const fixture = JSON.parse(readFileSync(badgeFixtureJson, 'utf8'));
      const feature = fixture.features.find((row: StatusFeatureRow) => row.maturity === 'beta');
      assert.ok(feature, 'badge fixture is missing a beta feature');
      assert.deepEqual(badgePillLabelsOrdered(feature), ['Built', 'Beta', 'Tested']);
      assertBadgePillsMatchPages(statusHtml, featuresHtml, feature);
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  });

  it('badge_matches_status_page_passes_for_fixture_with_state_stable_and_tested_proof', () => {
    const outDir = join(siteRoot, 'dist-badge-fixture');
    try {
      buildSiteWithStatusFixture(outDir, badgeFixtureJson);
      const statusHtml = readBuilt(join(outDir, 'status', 'index.html'));
      const featuresHtml = readBuilt(join(outDir, 'features', 'index.html'));
      const fixture = JSON.parse(readFileSync(badgeFixtureJson, 'utf8'));
      const feature = fixture.features.find((row: StatusFeatureRow) => row.maturity === 'stable');
      assert.ok(feature, 'badge fixture is missing a stable feature');
      assert.deepEqual(badgePillLabelsOrdered(feature), ['Built', 'Stable', 'Tested']);
      assertBadgePillsMatchPages(statusHtml, featuresHtml, feature);
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  });

  it('badge_matches_status_page_fails_when_features_page_and_status_table_pills_differ', () => {
    const feature: StatusFeatureRow = {
      id: 'schematic-wires-and-buses',
      state: 'built',
      maturity: 'beta',
      proof: 'tested',
    };
    const labels = badgePillLabelsOrdered(feature);
    assert.deepEqual(labels, ['Built', 'Beta', 'Tested']);
    const statusHtml = statusTableRowFragment(feature.id, labels);
    const matchingFeatures = featuresBadgeFragment(feature.id, labels);
    assertBadgePillsMatchPages(statusHtml, matchingFeatures, feature);

    const wrongOrder = ['Built', 'Tested', 'Beta'];
    assert.throws(() => {
      assertBadgePillsMatchPages(
        statusHtml,
        featuresBadgeFragment(feature.id, wrongOrder),
        feature,
      );
    });
    assert.throws(() => {
      assertBadgePillsMatchPages(
        statusTableRowFragment(feature.id, wrongOrder),
        matchingFeatures,
        feature,
      );
    });
  });
});

describe('default_values_get_no_badge_on_built_pages', () => {
  it('draws no Alpha or Unlinked pill anywhere', () => {
    for (const page of [builtPage, builtFeatures, builtHome]) {
      const texts = pillTexts(readBuilt(page));
      assert.ok(!texts.includes('Alpha'), `${page} draws an Alpha pill`);
      assert.ok(!texts.includes(STATE_LABELS.unlinked), `${page} draws an Unlinked pill`);
    }
  });
});

describe('unknown_badge_id_fails_the_build', () => {
  it('exits non-zero when a page renders StatusBadge with an unlisted id', () => {
    const probePage = join(siteRoot, 'src/pages/badge-probe.astro');
    const outDir = join(siteRoot, 'dist-badge-probe');
    writeFileSync(
      probePage,
      `---
import StatusBadge from '../components/status/StatusBadge.astro';
---
<StatusBadge id="not-a-real-feature-id" />
`,
    );
    rmSync(outDir, { recursive: true, force: true });
    try {
      assert.throws(
        () =>
          execFileSync('npx', ['astro', 'build', '--outDir', outDir], {
            cwd: siteRoot,
            stdio: 'pipe',
          }),
        (err: unknown) => {
          const failure = err as Error & { stderr?: Buffer; stdout?: Buffer };
          const out = `${failure.stderr ?? ''}${failure.stdout ?? ''}${failure.message}`;
          return /unknown feature id/.test(out);
        },
      );
    } finally {
      rmSync(probePage, { force: true });
      rmSync(outDir, { recursive: true, force: true });
    }
  });
});

describe('owner_untested_built_item_shows_the_mark', () => {
  it('marks a built issue the owner has not run', () => {
    assert.equal(ownerUntestedMark({ state: 'built', owner_tested: false }), OWNER_UNTESTED_MARK);
    assert.equal(ownerUntestedMark({ state: 'built', owner_tested: true }), null);
    assert.equal(ownerUntestedMark({ state: 'ready', owner_tested: false }), null);
    const html = readBuilt(builtPage);
    const data = loadStatusData();
    const needsMark = data.issues.some((issue) => ownerUntestedMark(issue));
    if (needsMark) {
      assert.ok(html.includes(OWNER_UNTESTED_MARK), 'built page is missing the owner mark');
    }
  });
});

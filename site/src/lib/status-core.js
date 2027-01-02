// Status snapshot helpers shared by the /status/ page and the node tests.
// Context: the page reads site/src/data/status.json. Sample data is used only when that
// file is missing and SITE_STATUS_SAMPLE=1.
// Rules: never invent timeline points, releases, or maturity the snapshot does not carry.
// Do not: fetch the network from this module.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  MATURITY_LABELS,
  NO_RELEASE_NOTICE,
  OWNER_UNTESTED_MARK,
  PROOF_LABELS,
  STALE_AFTER_DAYS,
  STATE_LABELS,
} from '../data/status-definitions.ts';

export {
  MATURITY_LABELS,
  NO_RELEASE_NOTICE,
  OWNER_UNTESTED_MARK,
  STALE_AFTER_DAYS,
  STATE_LABELS,
};

const SHIPPED_STATES = ['awaiting-test', 'built', 'released'];

/**
 * Pill text for one feature row from the snapshot. A value that is only the default is null and
 * gets no pill: `alpha` is what an entry has when nobody set a level, and `unlinked` is what it
 * has when no issue is linked. Every listed feature already ships, so a state from before the
 * merge only means the issue's tags were never updated, and it gets no pill either.
 */
export function badgeLabelsForFeature(feature) {
  const { state, maturity, proof } = feature ?? {};
  return {
    state: SHIPPED_STATES.includes(state) ? STATE_LABELS[state] : null,
    maturity: maturity === 'beta' || maturity === 'stable' ? MATURITY_LABELS[maturity] : null,
    proof: proof === 'tested' ? PROOF_LABELS.tested : null,
  };
}

/** Pill labels in display order: delivery state, maturity level, then tested proof. */
export function badgePillLabelsOrdered(feature) {
  const labels = badgeLabelsForFeature(feature);
  return [labels.state, labels.maturity, labels.proof].filter((label) => label !== null);
}

/**
 * Snapshot row for a status badge. Listed ids come from features.yaml; a listed id not yet in
 * the snapshot is undefined and draws no pills. An id that is not listed fails the build.
 */
export function featureForStatusBadge(data, id, listedFeatureIds) {
  if (!listedFeatureIds.has(id)) {
    throw new Error(`status badge: unknown feature id \`${id}\``);
  }
  return data.features.find((row) => row.id === id);
}

const DATA_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'data');

export function loadStatusData(dir = DATA_DIR, env = process.env) {
  const override = env.SITE_STATUS_JSON;
  if (override && existsSync(override)) return JSON.parse(readFileSync(override, 'utf8'));
  const real = join(dir, 'status.json');
  const sample = join(dir, 'status.sample.json');
  if (existsSync(real)) return JSON.parse(readFileSync(real, 'utf8'));
  if (env.SITE_STATUS_SAMPLE === '1' && existsSync(sample)) {
    return JSON.parse(readFileSync(sample, 'utf8'));
  }
  throw new Error('status.json is missing, and sample data is off');
}

export function stateLabel(state) {
  return STATE_LABELS[state] ?? state;
}

export function releaseNotice(latest) {
  return latest && String(latest).trim() ? latest : NO_RELEASE_NOTICE;
}

export function isStale(data, now = new Date()) {
  if (data.stale) return true;
  const generated = Date.parse(data.generated_at);
  if (Number.isNaN(generated)) return true;
  return now.getTime() - generated > STALE_AFTER_DAYS * 24 * 60 * 60 * 1000;
}

export function ownerUntestedMark(issue) {
  if (issue.state === 'built' && issue.owner_tested === false) return OWNER_UNTESTED_MARK;
  return null;
}

export function milestoneKey(value) {
  if (!value) return '';
  return String(value).trim().toLowerCase();
}

export function issuesForMilestone(issues, milestone) {
  const key = milestoneKey(milestone);
  return issues.filter((issue) => milestoneKey(issue.milestone) === key);
}

export function roadmapForMilestone(lines, milestone) {
  const key = milestoneKey(milestone);
  return lines.filter((line) => milestoneKey(line.milestone) === key);
}

export function milestoneNames(data) {
  const names = new Map();
  for (const line of data.roadmap) names.set(milestoneKey(line.milestone), line.milestone);
  for (const issue of data.issues) {
    if (!issue.milestone) continue;
    const key = milestoneKey(issue.milestone);
    if (!names.has(key)) names.set(key, String(issue.milestone).toUpperCase());
  }
  return [...names.values()].sort((a, b) => a.localeCompare(b, 'en'));
}

export function groupedIssues(issues) {
  return {
    now: issues.filter((issue) => issue.state === 'in-progress'),
    next: issues.filter((issue) => issue.state === 'ready'),
    later: issues.filter((issue) => issue.state === 'planned'),
  };
}

export function timelinePoints(data) {
  return Array.isArray(data.timeline) ? data.timeline : [];
}

export function shortSha(sha) {
  if (!sha) return 'unknown';
  return sha.slice(0, 12);
}

export function ciResultText(run) {
  return run ? 'green' : 'no green run recorded';
}

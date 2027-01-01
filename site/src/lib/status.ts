// Typed wrappers around status-core.js for the Astro pages.
// loadStatusData uses Vite globs so the prerender bundle still finds the JSON files.
import { existsSync, readFileSync } from 'node:fs';

const realMods = import.meta.glob('../data/status.json', { eager: true, import: 'default' });
const sampleMods = import.meta.glob('../data/status.sample.json', { eager: true, import: 'default' });

export function loadStatusData(): StatusData {
  const override = process.env.SITE_STATUS_JSON;
  if (override && existsSync(override)) {
    return JSON.parse(readFileSync(override, 'utf8')) as StatusData;
  }
  const real = Object.values(realMods)[0] as StatusData | undefined;
  if (real) return real;
  const sampleOn = process.env.SITE_STATUS_SAMPLE === '1';
  const sample = Object.values(sampleMods)[0] as StatusData | undefined;
  if (sampleOn && sample) return sample;
  throw new Error('status.json is missing, and sample data is off');
}

export {
  badgeLabelsForFeature,
  badgePillLabelsOrdered,
  featureForStatusBadge,
  ciResultText,
  groupedIssues,
  isStale,
  issuesForMilestone,
  milestoneKey,
  milestoneNames,
  ownerUntestedMark,
  releaseNotice,
  roadmapForMilestone,
  shortSha,
  stateLabel,
  timelinePoints,
} from './status-core.js';

export type { ProofId, StateId } from '../data/status-definitions';

export interface CiRun {
  url: string;
  head_sha: string;
  created_at: string;
}

export interface StatusIssue {
  number: number;
  title: string;
  url: string;
  state: string;
  blocked: boolean;
  blocked_by: number[];
  owner_tested: boolean;
  /** The old tracker number, for references written before the move. */
  migrated_from?: number;
  milestone: string | null;
  tags: string[];
  merges: unknown[];
}

export interface StatusFeature {
  id: string;
  area: string;
  title: string;
  listed_status: string;
  maturity: string;
  platforms: Record<string, string>;
  state: string;
  issues: number[];
  proof: string;
}

export interface RoadmapLine {
  milestone: string;
  text: string;
  checked: boolean;
  scope: 'full' | 'subset';
  issues: number[];
  state: string;
}

export interface TimelinePoint {
  date: string;
  lines_in_scope: number;
  lines_built: number;
}

export interface StatusData {
  schema_version: number;
  generated_at: string;
  stale: boolean;
  source: {
    repo: string;
    main_sha: string | null;
    last_green_ci: CiRun | null;
    latest_release: string | null;
    api_requests: number;
  };
  counts: {
    issues_by_state: Record<string, number>;
    features_by_proof: Record<string, number>;
  };
  features: StatusFeature[];
  roadmap: RoadmapLine[];
  issues: StatusIssue[];
  warnings: string[];
  timeline?: TimelinePoint[];
}

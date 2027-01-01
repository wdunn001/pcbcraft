import type { StatusData, StatusFeature, StatusIssue, RoadmapLine, TimelinePoint, CiRun } from './status';

export const STATE_LABELS: Record<string, string>;
export const MATURITY_LABELS: Record<string, string>;
export function badgeLabelsForFeature(
  feature: { state?: string; maturity?: string; proof?: string } | undefined,
): {
  state: string | null;
  maturity: string | null;
  proof: string | null;
};
export function badgePillLabelsOrdered(
  feature: { state?: string; maturity?: string; proof?: string } | undefined,
): string[];
export function featureForStatusBadge(
  data: StatusData,
  id: string,
  listedFeatureIds: ReadonlySet<string>,
): StatusFeature | undefined;
export const OWNER_UNTESTED_MARK: string;
export const NO_RELEASE_NOTICE: string;
export const STALE_AFTER_DAYS: number;

export function loadStatusData(dir?: string, env?: NodeJS.ProcessEnv): StatusData;
export function stateLabel(state: string): string;
export function releaseNotice(latest: string | null | undefined): string;
export function isStale(data: Pick<StatusData, 'stale' | 'generated_at'>, now?: Date): boolean;
export function ownerUntestedMark(issue: Pick<StatusIssue, 'state' | 'owner_tested'>): string | null;
export function milestoneKey(value: string | null | undefined): string;
export function issuesForMilestone(issues: StatusIssue[], milestone: string): StatusIssue[];
export function roadmapForMilestone(lines: RoadmapLine[], milestone: string): RoadmapLine[];
export function milestoneNames(data: StatusData): string[];
export function groupedIssues(issues: StatusIssue[]): { now: StatusIssue[]; next: StatusIssue[]; later: StatusIssue[] };
export function timelinePoints(data: Pick<StatusData, 'timeline'> | Record<string, unknown>): TimelinePoint[];
export function shortSha(sha: string | null | undefined): string;
export function ciResultText(run: CiRun | null): string;

// Published wording for the status page. The page and the badges both import this file,
// so a state or maturity word is never typed twice.
// Context: maturity and platform tiers follow the coordinator defaults on epic #287.
// Rules: every pill carries the label text; colour is extra, never the only mark.
// Do not: invent a maturity the snapshot cannot prove.

export const STATE_IDS = [
  'planned',
  'ready',
  'in-progress',
  'awaiting-test',
  'built',
  'released',
  'unlinked',
] as const;

export type StateId = (typeof STATE_IDS)[number];

export const STATE_LABELS: Record<StateId, string> = {
  planned: 'Planned',
  ready: 'Ready',
  'in-progress': 'In progress',
  'awaiting-test': 'Awaiting test',
  built: 'Built',
  released: 'Released',
  unlinked: 'Unlinked',
};

export const STATE_DESCRIPTIONS: Record<StateId, string> = {
  planned: 'On the roadmap. Work has not started.',
  ready: 'Ready to be worked on.',
  'in-progress': 'Claimed, in progress, or waiting on a pull request.',
  'awaiting-test': 'Waiting for the project owner to run it.',
  built: 'Merged into main, and a CI run after that merge is green.',
  released: 'Included in a numbered release.',
  unlinked: 'Listed as a feature, with no linked issue in this snapshot.',
};

export const STATE_TONES: Record<StateId, string> = {
  planned: 'muted',
  ready: 'cyan',
  'in-progress': 'gold',
  'awaiting-test': 'copper',
  built: 'mask',
  released: 'mask',
  unlinked: 'muted',
};

export const PROOF_IDS = ['tested', 'no-test'] as const;
export type ProofId = (typeof PROOF_IDS)[number];

export const PROOF_LABELS: Record<ProofId, string> = {
  tested: 'Tested',
  'no-test': 'No test',
};

export const PROOF_DESCRIPTIONS: Record<ProofId, string> = {
  tested: 'At least one automated test in this snapshot covers the feature.',
  'no-test': 'This snapshot records no automated test for the feature.',
};

export const MATURITY_IDS = ['alpha', 'beta', 'stable'] as const;
export type MaturityId = (typeof MATURITY_IDS)[number];

export const MATURITY_LABELS: Record<MaturityId, string> = {
  alpha: 'Alpha',
  beta: 'Beta',
  stable: 'Stable',
};

export const MATURITY_DESCRIPTIONS: Record<MaturityId, string> = {
  alpha:
    'The feature is in the main build. It may change or be removed in the next version, and a saved project that uses it may need to be made again. The project owner has not run it yet.',
  beta: 'The project owner has run it, and an automated test or a stored reference file covers it. Saved projects keep opening in later versions, and changes to it are listed in the changelog.',
  stable:
    'It is in a numbered release and described in the user guide. Saved projects are upgraded automatically when the format changes. It is not removed without a deprecation notice in an earlier release.',
};

export const TIER_IDS = ['tier-1', 'tier-2', 'tier-3'] as const;
export type TierId = (typeof TIER_IDS)[number];

export interface PlatformTier {
  id: TierId;
  label: string;
  summary: string;
  today: string;
}

export const PLATFORM_TIERS: PlatformTier[] = [
  {
    id: 'tier-1',
    label: 'Tier 1, built and tested',
    summary: 'Every change is built and tested on this platform before it is accepted.',
    today: 'Linux on x86_64, desktop app.',
  },
  {
    id: 'tier-2',
    label: 'Tier 2, built only',
    summary: 'Every release is built for this platform, but no automated test runs on it.',
    today: 'The browser build, and the Windows, macOS and Linux on arm64 desktop apps.',
  },
  {
    id: 'tier-3',
    label: 'Tier 3, code exists',
    summary: 'The code is there and may work, but nothing builds it automatically.',
    today: 'Nothing is Tier 3 today.',
  },
];

export const MILESTONE_GROUPS = {
  now: ['in-progress'],
  next: ['ready'],
  later: ['planned'],
} as const;

export const MILESTONE_GROUP_LABELS = {
  now: 'Now',
  next: 'Next',
  later: 'Later',
} as const;

export const MILESTONE_GROUP_DESCRIPTIONS = {
  now: 'In progress.',
  next: 'Ready.',
  later: 'Planned.',
} as const;

export const OWNER_UNTESTED_MARK = 'owner has not run it';
export const BLOCKED_FLAG = 'Blocked';
export const NO_RELEASE_NOTICE = 'No release yet';
export const STALE_AFTER_DAYS = 7;
export const STALE_BANNER = 'This snapshot is stale. The numbers may be older than the tracker.';
export const TIMELINE_MISSING =
  'This snapshot has no delivery timeline. ROADMAP history is not in the status data on main yet.';

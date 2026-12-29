// Release download file names for the /download page and the link gate.
// Context: the release draft job copies tagged packages to version-less names so
// `releases/latest/download/<name>` keeps working (see .github/workflows/release.yml).
// Rules: every `name` here must match a file the draft job attaches; use `latestDownloadUrl` for hrefs.
// Do not: list tagged-only names (source archives, standalone exe) or paths the workflow skips.
const REPO_URL = 'https://github.com/wdunn001/pcbcraft';

const LINUX_ARCHES = ['x86_64', 'aarch64'];

/** Suffixes the release workflow copies to version-less names for each Linux arch. */
const LINUX_SUFFIXES = [
  '.tar.gz',
  '.AppImage',
  '.AppImage.zsync',
  '.deb',
  '.rpm',
  '.flatpak',
  '.snap',
];

/**
 * Linux version-less names the release draft attaches (build-dist linux arches and packaging/linux outputs).
 * Used only by the link gate; must not reuse LINUX_ARCHES or LINUX_SUFFIXES.
 */
const ATTACHED_LINUX_VERSIONLESS_NAMES = [
  'pcbcraft-linux-x86_64.tar.gz',
  'pcbcraft-linux-x86_64.AppImage',
  'pcbcraft-linux-x86_64.AppImage.zsync',
  'pcbcraft-linux-x86_64.deb',
  'pcbcraft-linux-x86_64.rpm',
  'pcbcraft-linux-x86_64.flatpak',
  'pcbcraft-linux-x86_64.snap',
  'pcbcraft-linux-aarch64.tar.gz',
  'pcbcraft-linux-aarch64.AppImage',
  'pcbcraft-linux-aarch64.AppImage.zsync',
  'pcbcraft-linux-aarch64.deb',
  'pcbcraft-linux-aarch64.rpm',
  'pcbcraft-linux-aarch64.flatpak',
  'pcbcraft-linux-aarch64.snap',
];

/**
 * @typedef {{ label: string, name: string }} DownloadItem
 * @typedef {{ title: string, items: DownloadItem[] }} DownloadGroup
 */

/** @type {DownloadGroup[]} */
export const DOWNLOAD_GROUPS = [
  ...LINUX_ARCHES.map((arch) => ({
    title: arch === 'x86_64' ? 'Linux (x86_64)' : 'Linux (aarch64)',
    items: LINUX_SUFFIXES.map((suffix) => ({
      label: linuxLabel(suffix),
      name: `pcbcraft-linux-${arch}${suffix}`,
    })),
  })),
  {
    title: 'Windows (x86_64)',
    items: [
      { label: 'MSI installer', name: 'pcbcraft-windows-x86_64.msi' },
      { label: 'Portable zip', name: 'pcbcraft-windows-x86_64-portable.zip' },
      { label: 'Zip (loose executables)', name: 'pcbcraft-windows-x86_64.zip' },
    ],
  },
  {
    title: 'macOS (Apple silicon and Intel)',
    items: [
      { label: 'Tarball', name: 'pcbcraft-macos-universal.tar.gz' },
      { label: 'Disk image', name: 'pcbcraft-macos-universal.dmg' },
    ],
  },
  {
    title: 'Web build',
    items: [{ label: 'Static site zip', name: 'pcbcraft-web.zip' }],
  },
];

export const CHECKSUMS_ASSET = 'SHA256SUMS.txt';

/** Every file name linked from /download/ (including checksums). */
export function downloadAssetNames() {
  const names = DOWNLOAD_GROUPS.flatMap((g) => g.items.map((i) => i.name));
  names.push(CHECKSUMS_ASSET);
  return names;
}

/** GitHub URL for a permanent latest-release asset link. */
export function latestDownloadUrl(name, repoUrl = REPO_URL) {
  return `${repoUrl}/releases/latest/download/${encodeURIComponent(name)}`;
}

/**
 * Names the release draft job smoke-tests as version-less copies (parsed from release.yml).
 * @param {string} releaseWorkflowYaml
 */
export function requiredVersionlessFromReleaseWorkflow(releaseWorkflowYaml) {
  const lines = releaseWorkflowYaml.split(/\r?\n/);
  const start = lines.findIndex((line) => line.includes('for f in pcbcraft-linux-x86_64.tar.gz'));
  if (start < 0) {
    throw new Error('release.yml: missing required version-less asset list');
  }
  const chunk = lines.slice(start, start + 6).join('\n');
  const names = [...chunk.matchAll(/pcbcraft-[a-z0-9._-]+/g)].map((m) => m[0]);
  if (names.length === 0) throw new Error('release.yml: could not parse version-less asset names');
  return names;
}

/**
 * Suffixes on tagged artifacts the draft job copies to version-less names (release.yml case arm).
 * @param {string} releaseWorkflowYaml
 */
function versionlessCopySuffixesFromReleaseWorkflow(releaseWorkflowYaml) {
  const line = releaseWorkflowYaml
    .split(/\r?\n/)
    .find((row) => row.includes('*.AppImage') && row.includes('*.flatpak'));
  if (!line) {
    throw new Error('release.yml: missing version-less copy case pattern');
  }
  return new Set([...line.matchAll(/\*(\.[A-Za-z0-9.]+)/g)].map((m) => m[1]));
}

function linuxSuffixFromVersionlessName(name) {
  const m = name.match(/^pcbcraft-linux-(?:x86_64|aarch64)(.+)$/);
  if (!m) throw new Error(`not a linux version-less package name: ${name}`);
  return m[1];
}

/**
 * Linux package names the release draft attaches (case copy step plus Linux packaging outputs).
 * @param {string} releaseWorkflowYaml
 */
export function linuxVersionlessNamesFromReleaseWorkflow(releaseWorkflowYaml) {
  const copied = versionlessCopySuffixesFromReleaseWorkflow(releaseWorkflowYaml);
  const suffixes = [
    ...new Set(ATTACHED_LINUX_VERSIONLESS_NAMES.map((name) => linuxSuffixFromVersionlessName(name))),
  ];
  const missing = suffixes.filter((suffix) => !copied.has(suffix));
  if (missing.length) {
    throw new Error(`release.yml case pattern does not copy linux suffixes: ${missing.join(', ')}`);
  }
  return [...ATTACHED_LINUX_VERSIONLESS_NAMES];
}

/**
 * Every version-less package file the release draft job attaches (no SHA256SUMS).
 * @param {string} releaseWorkflowYaml
 */
export function versionlessPackageNamesFromReleaseWorkflow(releaseWorkflowYaml) {
  const explicit = requiredVersionlessFromReleaseWorkflow(releaseWorkflowYaml);
  const linuxFromWorkflow = explicit.filter((name) => name.startsWith('pcbcraft-linux-'));
  const linuxAttached = linuxVersionlessNamesFromReleaseWorkflow(releaseWorkflowYaml);
  const linuxTarballs = linuxAttached.filter((name) => name.endsWith('.tar.gz'));
  const missingWorkflow = linuxTarballs.filter((name) => !linuxFromWorkflow.includes(name));
  if (missingWorkflow.length) {
    throw new Error(`release.yml required list missing linux tarballs: ${missingWorkflow.join(', ')}`);
  }
  const extraWorkflow = linuxFromWorkflow.filter((name) => !linuxTarballs.includes(name));
  if (extraWorkflow.length) {
    throw new Error(`release.yml required list has unexpected linux names: ${extraWorkflow.join(', ')}`);
  }
  const nonLinux = explicit.filter((name) => !name.startsWith('pcbcraft-linux-'));
  return [...linuxAttached, ...nonLinux];
}

/** Catalog and release workflow version-less package names must match exactly. */
export function assertDownloadCatalogMatchesReleaseWorkflow(releaseWorkflowYaml) {
  const attached = versionlessPackageNamesFromReleaseWorkflow(releaseWorkflowYaml);
  const listed = downloadAssetNames().filter((name) => name !== CHECKSUMS_ASSET);
  const missing = attached.filter((name) => !listed.includes(name));
  if (missing.length) {
    throw new Error(`download catalog missing release workflow assets: ${missing.join(', ')}`);
  }
  const attachedSet = new Set(attached);
  const extra = listed.filter((name) => !attachedSet.has(name));
  if (extra.length) {
    throw new Error(`download catalog lists assets the release workflow does not attach: ${extra.join(', ')}`);
  }
}

/**
 * Parses `releases/latest/download/<name>` from page source or built HTML.
 * @param {string} text
 */
export function parseLatestDownloadNames(text) {
  const names = new Set();
  const re = /releases\/latest\/download\/([^"'?#\s]+)/g;
  for (const match of text.matchAll(re)) {
    names.add(decodeURIComponent(match[1]));
  }
  return [...names];
}

function linuxLabel(suffix) {
  switch (suffix) {
    case '.tar.gz':
      return 'Tarball (FHS tree)';
    case '.AppImage':
      return 'AppImage';
    case '.AppImage.zsync':
      return 'AppImage zsync metadata';
    case '.deb':
      return 'Debian package';
    case '.rpm':
      return 'RPM package';
    case '.flatpak':
      return 'Flatpak bundle';
    case '.snap':
      return 'Snap package';
    default:
      return suffix;
  }
}
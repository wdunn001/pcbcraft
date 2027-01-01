// Writes src/data/releases.json, the release list the Download page is built from.
// Context: runs before `astro build` and `astro dev`. GITHUB_TOKEN raises the API rate limit.
// Rules: on a failed read write `unavailable`, so the page links no files; with RELEASES_REQUIRED=1
// fail instead. Do not: invent entries or keep a committed copy of the output.
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const api = 'https://api.github.com/repos/wdunn001/pcbcraft/releases';
const out = join(dirname(fileURLToPath(import.meta.url)), '../src/data/releases.json');

async function get(url) {
  const headers = { accept: 'application/vnd.github+json', 'user-agent': 'pcbcraft-site' };
  if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const response = await fetch(url, { headers, signal: AbortSignal.timeout(20_000) });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.json();
}

const slim = (r) => ({
  tag_name: r.tag_name,
  draft: r.draft,
  prerelease: r.prerelease,
  published_at: r.published_at,
  assets: r.assets.map((a) => ({ name: a.name, state: a.state })),
});

let data;
try {
  // `latest` is the newest published stable release; GitHub answers 404 while there is none.
  const [latest, releases] = await Promise.all([get(`${api}/latest`), get(`${api}?per_page=50`)]);
  if (!releases) throw new Error('the release list was not found');
  data = { latest: latest && slim(latest), releases: releases.filter((r) => !r.draft).map(slim) };
  console.log(`releases: ${data.releases.length}, stable: ${data.latest?.tag_name ?? 'none'}`);
} catch (error) {
  if (process.env.RELEASES_REQUIRED === '1') throw error;
  console.warn(`releases: not read (${error.message}); the download page will link no files`);
  data = { unavailable: true };
}
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, `${JSON.stringify(data, null, 2)}\n`);

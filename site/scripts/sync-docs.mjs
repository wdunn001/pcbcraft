// Builds the website docs section from the repository pages. Context: the pages under docs/
// are the source. This script checks docs-map.json, then writes one Starlight page per mapped
// page into src/content/docs/docs/<section>/<slug>.md. The user guide, docs/guide/en/, is published
// by the same run. Those files are generated and ignored by git.
// Rules: runs before dev, check and build. Guide, howto and reference lose every markdown file
// on each run so an older hand-written copy cannot outrank docs/guide/en/. Mapped sections drop
// only pages marked generated. Links between mapped pages become relative site links.
// A link to an excluded page goes to its siteLinks page, or becomes plain text. Any other link into the repository points to GitHub.
// Do not: edit the generated pages. Edit the page under docs/ and run the build again.
import { readdirSync, readFileSync, writeFileSync, mkdirSync, rmSync, existsSync, statSync } from 'node:fs';
import { join, dirname, posix } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkMap, isExcluded, pageSlug } from './docs-map-core.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const siteDir = join(here, '..');
const docsDir = join(siteDir, '..', 'docs');
const outRoot = join(siteDir, 'src', 'content', 'docs', 'docs');
const guideDir = join(docsDir, 'guide', 'en');
// Guide section folder to the folder its pages are published in.
const GUIDE_SECTIONS = { start: 'guide', howto: 'howto', reference: 'reference' };
/** Starlight folders that syncGuide fills from docs/guide/en/ only. */
export const guideOutSections = new Set(Object.values(GUIDE_SECTIONS));
const REPO_URL = 'https://github.com/wdunn001/pcbcraft';
const PAGE_EXT = /\.(md|toml)$/;

/** Every page-like file under docs/, as paths relative to docs/ with forward slashes. */
export function listDocs(dir = docsDir, prefix = '') {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) out.push(...listDocs(full, `${prefix}${name}/`));
    else if (PAGE_EXT.test(name)) out.push(`${prefix}${name}`);
  }
  return out;
}

/** Reads docs-map.json. */
export function loadMap() {
  return JSON.parse(readFileSync(join(siteDir, 'docs-map.json'), 'utf8'));
}

function sitePath(file, entry) {
  return `${entry.section}/${pageSlug(file, entry)}`;
}

function rewriteLinks(body, file, map) {
  const fromDir = posix.dirname(file);
  const from = sitePath(file, map.pages[file]);
  const lines = body.split('\n');
  let fenced = false;
  return lines
    .map((line) => {
      if (/^\s*(```|~~~)/.test(line)) fenced = !fenced;
      if (fenced) return line;
      return line.replace(/\[([^\]]*)\]\(([^)\s]+)\)/g, (all, text, href) => {
        if (/^([a-z][a-z0-9+.-]*:|#|\/\/)/i.test(href)) return all;
        const [path, hash = ''] = href.split('#');
        const target = posix.normalize(posix.join(fromDir, path));
        const anchor = hash ? `#${hash}` : '';
        if (map.pages[target]) {
          const to = sitePath(target, map.pages[target]);
          const rel = posix.relative(`/docs/${from}/`, `/docs/${to}/`);
          return `[${text}](${rel}/${anchor})`;
        }
        const alt = map.siteLinks?.[target];
        if (alt) return `[${text}](${posix.relative(`/docs/${from}/`, `/docs/${alt}/`)}/${anchor})`;
        if (isExcluded(map, target)) return text;
        const inRepo = posix.normalize(posix.join('docs', target));
        if (inRepo.startsWith('..')) return text;
        const kind = existsSync(join(siteDir, '..', inRepo)) && statSync(join(siteDir, '..', inRepo)).isDirectory() ? 'tree' : 'blob';
        return `[${text}](${REPO_URL}/${kind}/main/${inRepo.replace(/\/$/, '')}${anchor})`;
      });
    })
    .join('\n');
}

/** First plain paragraph for Starlight front matter, with HTML comments removed. */
export function describe(body) {
  const withoutComments = body.replace(/<!--[\s\S]*?-->/g, '');
  for (const para of withoutComments.split(/\n\s*\n/)) {
    const text = para.trim();
    if (!text || /^(#|```|\||[-*] |\d+\. |>)/.test(text)) continue;
    const plain = text.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/[`*_]/g, '').replace(/\s+/g, ' ');
    return plain.length > 160 ? `${plain.slice(0, plain.lastIndexOf(' ', 157))}...` : plain;
  }
  return '';
}

/** Turns the guide directives into the app's words and shot ids into picture paths. */
export function renderGuide(body, english) {
  return body
    .replace(/\{\{ui:([^}]+)\}\}/g, (all, key) => {
      if (english[key] === undefined) throw new Error(`unknown ui key ${key}`);
      return `**${english[key]}**`;
    })
    .replace(/\{\{seen:([^}]+)\}\}/g, '**$1**')
    .replace(/\]\(shot:([a-z0-9-]+)\)/g, '](../../../../assets/guide/$1.png)');
}

/** Guide pages in index order, from docs/guide/en/index.toml. */
export function listGuidePages() {
  const index = readFileSync(join(guideDir, 'index.toml'), 'utf8');
  const pages = [];
  let section = '';
  for (const line of index.split('\n')) {
    const head = line.match(/^\[(\w+)\]/);
    if (head) section = head[1];
    const list = line.match(/^pages\s*=\s*(\[.*\])/);
    if (list) for (const name of JSON.parse(list[1])) pages.push({ section, name });
  }
  return pages;
}

/** Repo-relative paths for every Starlight page `sync` writes. */
export function listSyncedOutputRels() {
  const map = loadMap();
  const rels = [];
  for (const [file, entry] of Object.entries(map.pages)) {
    rels.push(`site/src/content/docs/docs/${entry.section}/${pageSlug(file, entry)}.md`);
  }
  for (const page of listGuidePages()) {
    const section = GUIDE_SECTIONS[page.section];
    if (!section) continue;
    const slug = page.name.replace(/\.md$/, '');
    rels.push(`site/src/content/docs/docs/${section}/${slug}.md`);
  }
  return rels;
}

/** Publishes docs/guide/en/ in the order its index.toml gives. */
export function syncGuide() {
  const english = JSON.parse(readFileSync(join(siteDir, '..', 'crates', 'text', 'strings', 'en.json'), 'utf8'));
  const pages = listGuidePages();
  const route = new Map(pages.map((p) => [`${p.section}/${p.name}`, `${GUIDE_SECTIONS[p.section]}/${p.name.replace(/\.md$/, '')}`]));
  pages.forEach((page, i) => {
    const file = `${page.section}/${page.name}`;
    const raw = readFileSync(join(guideDir, file), 'utf8').replace(/\r\n/g, '\n');
    const m = raw.match(/^---\n([\s\S]*?)\n---\n/);
    const title = m?.[1].match(/^title:\s*(.+)$/m)?.[1].trim();
    if (!title) throw new Error(`docs/guide/en/${file} needs a title`);
    const from = route.get(file);
    const body = renderGuide(raw.slice(m[0].length), english)
      .replace(/\[([^\]]*)\]\(([^)\s#]+\.md)(#[^)]*)?\)/g, (all, text, href, anchor = '') => {
        const target = route.get(posix.normalize(posix.join(page.section, href)));
        if (!target) throw new Error(`docs/guide/en/${file} links to ${href}, which is not a guide page`);
        return `[${text}](${posix.relative(`/docs/${from}/`, `/docs/${target}/`)}/${anchor})`;
      })
      .trim();
    const description = describe(body);
    const front = [
      '---',
      `title: ${JSON.stringify(title)}`,
      ...(description ? [`description: ${JSON.stringify(description)}`] : []),
      'sidebar:',
      `  order: ${i + 1}`,
      `# generated: docs/guide/en/${file}`,
      '---',
    ].join('\n');
    mkdirSync(join(outRoot, GUIDE_SECTIONS[page.section]), { recursive: true });
    writeFileSync(join(outRoot, `${from}.md`), `${front}\n\n${body}\n`);
  });
  return pages.length;
}

/** Drops markdown in a synced section before rewrite. Guide trees lose every page, including hand-written leftovers. */
export function clearSectionMarkdown(sectionDir, section) {
  for (const name of readdirSync(sectionDir)) {
    if (!name.endsWith('.md')) continue;
    const path = join(sectionDir, name);
    if (guideOutSections.has(section)) {
      rmSync(path);
      continue;
    }
    if (readFileSync(path, 'utf8').includes('generated: docs/')) rmSync(path);
  }
}

/** Writes the generated pages. Throws when the map has problems. */
export function sync() {
  const map = loadMap();
  const problems = checkMap(listDocs(), map);
  if (problems.length) throw new Error(`docs-map.json check failed:\n${problems.join('\n')}`);
  const dirs = new Set([...Object.values(map.pages).map((e) => e.section), ...Object.values(GUIDE_SECTIONS)]);
  for (const section of dirs) {
    const dir = join(outRoot, section);
    mkdirSync(dir, { recursive: true });
    clearSectionMarkdown(dir, section);
  }
  let order = 10;
  let count = 0;
  for (const [file, entry] of Object.entries(map.pages)) {
    const raw = readFileSync(join(docsDir, file), 'utf8').replace(/\r\n/g, '\n');
    const m = raw.match(/^# (.+)\n/);
    const title = m ? m[1].trim() : pageSlug(file, entry);
    const body = rewriteLinks(m ? raw.slice(m[0].length) : raw, file, map).trim();
    const description = describe(body);
    const front = [
      '---',
      `title: ${JSON.stringify(title)}`,
      ...(description ? [`description: ${JSON.stringify(description)}`] : []),
      'sidebar:',
      `  order: ${order++}`,
      `# generated: docs/${file}`,
      '---',
    ].join('\n');
    writeFileSync(join(outRoot, entry.section, `${pageSlug(file, entry)}.md`), `${front}\n\n${body}\n`);
    count++;
  }
  return count + syncGuide();
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    console.log(`docs synced: ${sync()} pages from docs/`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
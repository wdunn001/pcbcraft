// Builds every real-screenshot image of the site from the full-window captures of the app.
// Context: a capture is a full-window PNG of the app, one per name in site/shots.json (rendered by
// site/scripts/reshoot.sh into the captures directory). src/data/screens.json (product
// images, src/assets/screens/) and src/data/guide-shots.json (user guide images,
// src/assets/guide/) say which shot and which crop each file comes from.
// Each product image becomes WebP and PNG, plus a -m pair when it has a mobile crop. The social
// card is a crop scaled to 1200 by 630. Writes src/assets/screens/MANIFEST.md.
// Run: site/scripts/reshoot.sh takes the captures and runs this; by hand it is
// node scripts/make-screens.mjs --captures DIR [--site-only]   (needs sharp).
// --site-only leaves the user guide images as they are. The design page captures
// (src/assets/design/) are listed under `design` in screens.json.
// Do not: edit the files by hand, composite or retouch a capture; change a catalog and rerun.
// A missing capture or missing alt text fails the run.
import sharp from 'sharp';
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { manifestMarkdown } from './screen-manifest-preamble.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const arg = (n) => process.argv[process.argv.indexOf(n) + 1];
const dir = process.argv.includes('--captures') ? arg('--captures') : '';
if (!dir) throw new Error('usage: node scripts/make-screens.mjs --captures DIR   (DIR from site/scripts/reshoot.sh)');
const read = (p) => JSON.parse(readFileSync(join(root, p), 'utf8'));
const siteOnly = process.argv.includes('--site-only');
const catalog = read('src/data/screens.json');
const guide = read('src/data/guide-shots.json');
const shots = join(root, 'src/assets/screens');
const guideOut = join(root, 'src/assets/guide');
const designOut = join(root, 'src/assets/design');
const publicOut = join(root, 'public');
mkdirSync(shots, { recursive: true });
mkdirSync(guideOut, { recursive: true });
const rows = [];

function source(name) {
  const file = join(dir, `${name}.png`);
  if (!existsSync(file)) throw new Error(`missing capture ${file}; run site/scripts/reshoot.sh`);
  return file;
}
function crop(file, [left, top, width, height]) {
  return sharp(file).extract({ left, top, width, height });
}

for (const [id, e] of Object.entries(catalog.images)) {
  if (!e.alt || e.alt.length < 20) throw new Error(`${id}: alt text is required`);
  const file = source(e.source);
  const cut = async (box, name) => {
    const img = crop(file, box);
    await img.clone().webp({ quality: 88, effort: 6 }).toFile(join(shots, `${name}.webp`));
    await img.clone().png({ compressionLevel: 9, palette: true, quality: 95 }).toFile(join(shots, `${name}.png`));
  };
  await cut(e.crop, id);
  if (e.mobile) await cut(e.mobile, `${id}-m`);
  rows.push(`| ${id} | ${e.source} | ${e.crop[2]} x ${e.crop[3]} |`);
}

for (const [name, e] of Object.entries(guide.images)) {
  if (!siteOnly) await crop(source(e.source), e.crop).png({ compressionLevel: 9, palette: true, quality: 95 }).toFile(join(guideOut, `${name}.png`));
  rows.push(`| guide/${name} | ${e.source} | ${e.crop[2]} x ${e.crop[3]} |`);
}

// Design page captures; the images not listed here are mockups and are left alone.
for (const [id, e] of Object.entries(catalog.design)) {
  const img = e.crop ? crop(source(e.source), e.crop) : sharp(source(e.source));
  const { width, height } = await img.png({ compressionLevel: 9, palette: true, quality: 95 }).toFile(join(designOut, `${id}.png`));
  rows.push(`| design/${id} | ${e.source} | ${width} x ${height} |`);
}

const card = catalog.social;
await crop(source(card.source), card.crop).resize(...card.resize).png({ compressionLevel: 9, palette: true, quality: 95 }).toFile(join(publicOut, 'social-card.png'));
rows.push(`| social-card | ${card.source} | ${card.resize[0]} x ${card.resize[1]} |`);

writeFileSync(join(shots, 'MANIFEST.md'), manifestMarkdown(rows));
console.log(rows.join('\n'));

// Builds `guide/` MANIFEST.md rows from committed PNGs under src/assets/guide/.
// Contract: each row size comes from the file on disk, not from a crop catalog.
import sharp from 'sharp';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';

export const GUIDE_MANIFEST_CAPTURE = 'docs/shots/guide.scenes';

/** One manifest table row per committed guide PNG, sorted by id. Sizes come from sharp metadata. */
export async function guideManifestRows(guideDir) {
  const names = readdirSync(guideDir)
    .filter((file) => file.endsWith('.png'))
    .map((file) => file.slice(0, -'.png'.length))
    .sort();
  const rows = [];
  for (const name of names) {
    const file = join(guideDir, `${name}.png`);
    const meta = await sharp(file).metadata();
    const { width, height } = meta;
    if (!width || !height) throw new Error(`could not read size of ${file}`);
    rows.push(`| guide/${name} | ${GUIDE_MANIFEST_CAPTURE} | ${width} x ${height} |`);
  }
  return rows;
}
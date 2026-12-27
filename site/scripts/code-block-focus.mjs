// Post-build step: expressive-code terminal frames scroll horizontally; axe
// scrollable-region-focusable requires those regions to be keyboard focusable.
// Context: download/index.astro sets tabindex on <pre> by hand; Starlight docs
// do not. Run after externalize-inline.mjs (npm run build).
// Do not: relax check-a11y.mjs to ignore this rule.
import { readdirSync, readFileSync, writeFileSync, statSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = join(dirname(fileURLToPath(import.meta.url)), '..', 'dist');

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) yield* walk(p);
    else if (p.endsWith('.html')) yield p;
  }
}

let blocks = 0;
for (const file of walk(dist)) {
  const html = readFileSync(file, 'utf8');
  const next = html.replace(/<pre(\s)(?![^>]*\btabindex=)(?=[^>]*\bdata-language=)/g, (all, gap) => {
    blocks += 1;
    return `<pre tabindex="0"${gap}`;
  });
  if (next !== html) writeFileSync(file, next);
}
console.log(`code-block-focus: tabindex on ${blocks} doc code blocks`);
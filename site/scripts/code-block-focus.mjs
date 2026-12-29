// Post-build step: expressive-code frames, wide markdown tables, and status
// table scroll wrappers scroll horizontally; axe scrollable-region-focusable
// requires those regions to be keyboard focusable. Context:
// download/index.astro sets tabindex on <pre> by hand; Starlight docs do not.
// Status tables use div.scroll without tabindex. Run after
// externalize-inline.mjs (npm run build).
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

let pres = 0;
let tables = 0;
let scrolls = 0;
for (const file of walk(dist)) {
  const orig = readFileSync(file, 'utf8');
  let html = orig;
  html = html.replace(/<pre(\s)(?![^>]*\btabindex=)(?=[^>]*\bdata-language=)/g, (_all, gap) => {
    pres += 1;
    return `<pre tabindex="0"${gap}`;
  });
  html = html.replace(/<table(?![^>]*\btabindex=)((?:\s[^>]*)?>)/g, (_all, rest) => {
    tables += 1;
    return `<table tabindex="0"${rest}`;
  });
  html = html.replace(/<div class="scroll"(\s)(?![^>]*\btabindex=)/g, (_all, gap) => {
    scrolls += 1;
    return `<div class="scroll" tabindex="0"${gap}`;
  });
  if (html !== orig) writeFileSync(file, html);
}
console.log(`code-block-focus: tabindex on ${pres} code blocks, ${tables} tables, ${scrolls} scroll wrappers`);
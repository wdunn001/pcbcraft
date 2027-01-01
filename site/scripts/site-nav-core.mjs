// Canonical paths for site navigation tests. Context: docs-map.json maps docs/ci.md to the
// contributing section. Marketing pages and the docs index must use the same relative href.
// Rules: derive the path from the map so a slug change updates one place. Do not hardcode
// paths in tests without calling ciContributorDocPath here.
import { pageSlug } from './docs-map-core.mjs';
import { loadMap } from './sync-docs.mjs';

const CI_SOURCE = 'ci.md';

/** Relative href under the Starlight docs root, with trailing slash (for example contributing/ci/). */
export function ciContributorDocPath() {
  const map = loadMap();
  const entry = map.pages[CI_SOURCE];
  if (!entry) throw new Error(`docs-map.json must map ${CI_SOURCE}`);
  return `${entry.section}/${pageSlug(CI_SOURCE, entry)}/`;
}

/** Path segment after docs/ for marketing url(), with trailing slash. */
export function ciContributorDocsUrlPath() {
  return `docs/${ciContributorDocPath()}`;
}
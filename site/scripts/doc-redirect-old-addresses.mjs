// Frozen old documentation URLs that must stay in the Astro redirect map.
// Update this list when adding or removing redirects in doc-redirects.mjs.
// Do not build this list from the live redirect map.
export const frozenDocRedirectSourceKeys = [
  '/docs/contributing/agent-briefs/',
  '/docs/contributing/agent-enricher/',
  '/docs/contributing/agent-researcher/',
  '/docs/contributing/agent-reviewer/',
  '/docs/contributing/agent-worker/',
  '/docs/contributing/craft-launcher/',
  '/docs/contributing/design-system/',
  '/docs/contributing/doc-standard/',
  '/docs/contributing/releasing/',
  '/docs/contributing/tagging/',
  '/docs/contributing/testing-standard/',
  '/docs/guide/checks/',
  '/docs/guide/draw-schematic/',
  '/docs/guide/layers-tree/',
  '/docs/guide/place-parts/',
  '/docs/guide/plot-files/',
  '/docs/guide/route-board/',
  '/docs/guide/saving/',
  '/docs/guide/update-board-from-schematic/',
  '/docs/reference/architecture/',
  '/docs/reference/overview/',
  '/docs/reference/passive-series/',
  '/docs/reference/platform-providers/',
  '/docs/reference/validation/',
  '/docs/use/accessibility-wcag/',
  '/docs/use/accessibility/',
  '/docs/use/capabilities/',
  '/docs/use/fiber-laser/',
  '/docs/use/layout/',
  '/docs/use/library-tab/',
  '/docs/use/localization/',
  '/docs/use/page-layouts/',
  '/docs/use/part-sourcing/',
  '/docs/use/tool-modifiers/',
  '/docs/use/tooltips/',
];

/** @param {Record<string, string>} redirects */
export function assertFrozenOldAddressesCoveredByRedirectMap(redirects) {
  for (const sourceKey of frozenDocRedirectSourceKeys) {
    if (!Object.hasOwn(redirects, sourceKey)) {
      throw new Error(`redirect map missing old address: ${sourceKey}`);
    }
  }
}

/** @param {Record<string, string>} redirects */
export function assertRedirectMapKeysCoveredByFrozenList(redirects) {
  const frozen = new Set(frozenDocRedirectSourceKeys);
  for (const sourceKey of Object.keys(redirects)) {
    if (!frozen.has(sourceKey)) {
      throw new Error(`frozen old-address list missing redirect map key: ${sourceKey}`);
    }
  }
}

/** @param {Record<string, string>} redirects */
export function assertRedirectMapMatchesFrozenOldAddresses(redirects) {
  assertFrozenOldAddressesCoveredByRedirectMap(redirects);
  assertRedirectMapKeysCoveredByFrozenList(redirects);
}
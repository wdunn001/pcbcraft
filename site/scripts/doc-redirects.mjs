// Old documentation URLs before docs/guide/en/ replaced hand-written pages. Each key is a
// trailing-slash path relative to /docs/; values are the replacement path, or '' for /docs/.
export const guideDocRedirects = {
  'guide/draw-schematic/': 'howto/schematic/',
  'guide/layers-tree/': 'howto/layout/',
  'guide/place-parts/': 'howto/library/',
  'guide/plot-files/': 'howto/board-factory/',
  'guide/route-board/': 'howto/layout/',
  'guide/saving/': 'howto/files/',
  'guide/update-board-from-schematic/': 'howto/layout/',
  'guide/checks/': 'howto/checks/',
};

/** Former synced pages under use/, mapped to the closest user guide page. */
export const useDocRedirects = {
  'use/capabilities/': 'guide/getting-started/',
  'use/page-layouts/': 'guide/window/',
  'use/library-tab/': 'howto/library/',
  'use/tool-modifiers/': 'reference/tools/',
  'use/layout/': 'howto/layout/',
  'use/part-sourcing/': 'howto/library/',
  'use/tooltips/': 'reference/tools/',
  'use/accessibility/': 'howto/help/',
  'use/accessibility-wcag/': 'howto/help/',
  'use/localization/': 'reference/settings/',
  'use/fiber-laser/': 'howto/fiber-laser/',
};

/** Former reference pages that are no longer published on the site. */
export const referenceDocRedirects = {
  'reference/overview/': 'reference/menus/',
  'reference/passive-series/': 'howto/library/',
  'reference/architecture/': 'guide/getting-started/',
  'reference/platform-providers/': 'reference/settings/',
  'reference/validation/': 'reference/checks/',
};

/** Former contributing pages except ci/, which still publishes at the same address. */
export const contributingDocRedirects = {
  'contributing/craft-launcher/': '',
  'contributing/releasing/': '',
  'contributing/testing-standard/': '',
  'contributing/doc-standard/': '',
  'contributing/tagging/': '',
  'contributing/design-system/': '',
  'contributing/agent-briefs/': '',
  'contributing/agent-worker/': '',
  'contributing/agent-reviewer/': '',
  'contributing/agent-researcher/': '',
  'contributing/agent-enricher/': '',
};

export const allDocRedirects = {
  ...guideDocRedirects,
  ...useDocRedirects,
  ...referenceDocRedirects,
  ...contributingDocRedirects,
};

/**
 * Astro redirect map. Source keys are under `/docs/` without `base`; Astro prefixes `base` when
 * matching. Destinations are the final browser paths, so they include `base` when it is not `/`.
 */
export function astroDocRedirects(base = '/') {
  const prefix = base === '/' ? '' : base.replace(/\/$/, '');
  const out = {};
  for (const [from, to] of Object.entries(allDocRedirects)) {
    const dest = to === '' ? `${prefix}/docs/` : `${prefix}/docs/${to}`;
    out[`/docs/${from}`] = dest;
  }
  return out;
}

/** Public URL path for a redirect source after Astro applies `base`. */
export function astroDocRedirectPublicPath(base, sourceKey) {
  if (base === '/') return sourceKey;
  return `${base.replace(/\/$/, '')}${sourceKey}`;
}

/** Relative path under `dist/` for a built redirect source page (matches `check-links.mjs`). */
export function astroDocRedirectDistRel(base, sourceKey) {
  const from = astroDocRedirectPublicPath(base, sourceKey);
  const rel = from.startsWith(base) ? from.slice(base.length) : from.replace(/^\//, '');
  return rel.endsWith('.html') ? rel : `${rel}index.html`;
}
// Old hand-written guide URLs from before docs/guide/en/ was published. Each entry maps a
// trailing-slash path under /docs/ to the replacement page.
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

/** Astro redirect keys and targets, with leading slashes and the docs prefix. */
export function astroDocRedirects(base = '/') {
  const prefix = base === '/' ? '' : base.replace(/\/$/, '');
  const out = {};
  for (const [from, to] of Object.entries(guideDocRedirects)) {
    out[`${prefix}/docs/${from}`] = `${prefix}/docs/${to}`;
  }
  return out;
}
// Unit tests for documentation URL redirects. Test names: doc_redirect_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  allDocRedirects,
  astroDocRedirectDistRel,
  astroDocRedirectPublicPath,
  astroDocRedirects,
} from './doc-redirects.mjs';

test('doc_redirect_keys_use_trailing_slashes_under_docs', () => {
  for (const from of Object.keys(allDocRedirects)) {
    assert.ok(from.endsWith('/'), `from path must end with /: ${from}`);
    assert.ok(!from.startsWith('/'), `from path must be relative: ${from}`);
  }
});

test('doc_redirect_targets_are_empty_or_trailing_slash_paths', () => {
  for (const [from, to] of Object.entries(allDocRedirects)) {
    assert.ok(to === '' || to.endsWith('/'), `bad target for ${from}: ${to}`);
    assert.notEqual(from, to, `redirect must move somewhere: ${from}`);
  }
});

test('astro_doc_redirects_honour_site_base', () => {
  const base = '/demo/';
  const withBase = astroDocRedirects(base);
  const key = '/docs/use/capabilities/';
  assert.ok(Object.hasOwn(withBase, key));
  assert.equal(withBase[key], '/demo/docs/guide/getting-started/');
  assert.equal(astroDocRedirectPublicPath(base, key), '/demo/docs/use/capabilities/');
});

test('a_build_with_site_base_shows_where_redirect_pages_are_written', () => {
  const base = '/pcbcraft/';
  const sourceKey = '/docs/use/capabilities/';
  const redirects = astroDocRedirects(base);
  assert.ok(Object.hasOwn(redirects, sourceKey), 'redirect map keys must omit base');
  assert.equal(redirects[sourceKey], '/pcbcraft/docs/guide/getting-started/');
  assert.equal(astroDocRedirectPublicPath(base, sourceKey), '/pcbcraft/docs/use/capabilities/');
  assert.equal(astroDocRedirectDistRel(base, sourceKey), 'docs/use/capabilities/index.html');
});

test('each_old_address_under_base_redirects_with_base_once_in_source_and_destination', () => {
  const base = '/pcbcraft/';
  const redirects = astroDocRedirects(base);
  const segment = '/pcbcraft/';
  for (const [sourceKey, dest] of Object.entries(redirects)) {
    assert.ok(sourceKey.startsWith('/docs/'), `source key must omit base: ${sourceKey}`);
    assert.ok(!sourceKey.includes(segment), `source key must not include base: ${sourceKey}`);
    const from = astroDocRedirectPublicPath(base, sourceKey);
    assert.equal(from.split(segment).length - 1, 1, `from path has base once: ${from}`);
    assert.equal(dest.split(segment).length - 1, 1, `dest path has base once: ${dest}`);
    assert.ok(dest.startsWith(segment), `destination must start with base: ${dest}`);
  }
});

test('passive_series_old_url_redirects_to_library_or_passive_topic', () => {
  assert.equal(allDocRedirects['reference/passive-series/'], 'howto/library/');
  const root = astroDocRedirects('/');
  assert.equal(
    root['/docs/reference/passive-series/'],
    '/docs/howto/library/',
  );
});
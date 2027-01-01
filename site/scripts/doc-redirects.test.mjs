// Unit tests for documentation URL redirects. Test names: doc_redirect_*.
import test from 'node:test';
import assert from 'node:assert/strict';
import { allDocRedirects, astroDocRedirects } from './doc-redirects.mjs';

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
  const withBase = astroDocRedirects('/demo/');
  const key = '/demo/docs/use/capabilities/';
  assert.ok(Object.hasOwn(withBase, key));
  assert.equal(withBase[key], '/demo/docs/guide/getting-started/');
});

test('passive_series_old_url_redirects_to_library_or_passive_topic', () => {
  assert.equal(allDocRedirects['reference/passive-series/'], 'howto/library/');
  const root = astroDocRedirects('/');
  assert.equal(
    root['/docs/reference/passive-series/'],
    '/docs/howto/library/',
  );
});
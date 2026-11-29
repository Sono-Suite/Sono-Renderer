import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveSitePath } from '../src/lib/routing/site.ts';

const config = {
  personalHosts: 'nexint.ca, www.nexint.ca',
  sonolusHosts: 'sono.nexint.ca',
  localSite: 'personal'
} as const;

test('preserves the existing personal shell for recognized hosts without altering public URLs', () => {
  assert.equal(resolveSitePath(new URL('https://nexint.ca/'), config), '/_site');
  assert.equal(resolveSitePath(new URL('https://www.nexint.ca/'), config), '/_site');
  const url = new URL('https://sono.nexint.ca/sonolus?localization=en');
  assert.equal(resolveSitePath(url, config), '/_site/sonolus');
  assert.equal(url.pathname, '/sonolus');
  assert.equal(url.search, '?localization=en');
  assert.equal(resolveSitePath(new URL('https://unexpected.example/'), config), '/_site/unknown-host');
});

test('preserves the existing personal shell on localhost with no DNS dependency', () => {
  for (const host of ['localhost:5173', '127.0.0.1:5173', '[::1]:5173']) {
    assert.equal(resolveSitePath(new URL(`http://${host}/`), config), '/_site');
    assert.equal(resolveSitePath(new URL(`http://${host}/`), { ...config, localSite: 'sonolus' }), '/_site');
  }
});

test('preserves configured base paths while rerouting host-specific layouts', () => {
  const prefixed = { ...config, basePath: '/server' };
  assert.equal(
    resolveSitePath(new URL('https://sono.nexint.ca/server/levels/example?lang=en'), prefixed),
    '/server/_site/levels/example'
  );
  assert.equal(resolveSitePath(new URL('https://nexint.ca/server/'), prefixed), '/server/_site');
  assert.equal(resolveSitePath(new URL('https://nexint.ca/outside/'), prefixed), undefined);
});

test('rejects ambiguous host assignments', () => {
  assert.throws(() => resolveSitePath(new URL('https://nexint.ca/'), {
    ...config, sonolusHosts: 'nexint.ca'
  }), /must not overlap/);
});

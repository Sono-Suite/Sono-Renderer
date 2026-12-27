import test from 'node:test';
import assert from 'node:assert/strict';
import {
  createWryDesktopTransport,
  desktopOriginFromHref,
  isDesktopShellScope,
  type DesktopIpcScope
} from '../src/lib/renderer/desktop-transport.ts';
import { isTrustedDesktopOrigin } from '../src/lib/renderer/desktop-adapter.ts';

function fakeScope(href: string) {
  const posted: string[] = [];
  const scope: DesktopIpcScope = {
    ipc: { postMessage: (raw: string) => void posted.push(raw) },
    location: { href }
  };
  return { scope, posted };
}

test('isDesktopShellScope detects only a window.ipc.postMessage bridge', () => {
  assert.equal(isDesktopShellScope({}), false);
  assert.equal(isDesktopShellScope(undefined), false);
  assert.equal(isDesktopShellScope({ ipc: {} }), false);
  assert.equal(isDesktopShellScope({ ipc: { postMessage: () => {} } }), true);
});

test('desktop origin derivation yields origins the trusted-origin check accepts', () => {
  assert.equal(desktopOriginFromHref('sono://localhost/renderer'), 'sono://localhost');
  assert.equal(desktopOriginFromHref('http://sono.localhost/renderer'), 'http://sono.localhost');
  assert.equal(desktopOriginFromHref('https://sono.localhost/x?y=1'), 'https://sono.localhost');
  assert.equal(desktopOriginFromHref('https://evil.example/renderer'), 'https://evil.example');
  assert.equal(desktopOriginFromHref('file:///C:/x.html'), '');
  assert.equal(isTrustedDesktopOrigin(desktopOriginFromHref('sono://localhost/renderer')), true);
  assert.equal(isTrustedDesktopOrigin(desktopOriginFromHref('http://sono.localhost/renderer')), true);
  assert.equal(isTrustedDesktopOrigin(desktopOriginFromHref('https://evil.example/renderer')), false);
});

test('createWryDesktopTransport posts raw envelopes through window.ipc and reports the page origin', () => {
  const { scope, posted } = fakeScope('sono://localhost/renderer');
  const { transport } = createWryDesktopTransport(scope);
  assert.equal(transport.origin, 'sono://localhost');
  transport.postMessage('{"kind":"request"}');
  assert.deepEqual(posted, ['{"kind":"request"}']);
});

test('createWryDesktopTransport refuses to build without the native bridge', () => {
  assert.throws(() => createWryDesktopTransport({ location: { href: 'sono://localhost/' } }), /not available/);
});

test('attach delivers string literals and object payloads, and detach removes only its own receiver', () => {
  const { scope } = fakeScope('http://sono.localhost/renderer');
  const received: string[] = [];
  const { attach } = createWryDesktopTransport(scope);
  const detach = attach((raw) => received.push(raw));
  assert.equal(typeof scope.__sonoIpcReceive, 'function');

  scope.__sonoIpcReceive?.('{"kind":"event"}');
  scope.__sonoIpcReceive?.({ kind: 'response' });
  assert.deepEqual(received, ['{"kind":"event"}', '{"kind":"response"}']);

  const replacement = (): void => {};
  scope.__sonoIpcReceive = replacement;
  detach();
  assert.equal(scope.__sonoIpcReceive, replacement, 'detach must not remove a foreign receiver');
});

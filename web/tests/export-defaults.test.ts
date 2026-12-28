import assert from 'node:assert/strict';
import test from 'node:test';
import { defaultExportContainer, savedExportContainer, type EncoderSupportEnvironment } from '../src/lib/renderer/export-defaults.ts';

const CHROME = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36';
const FIREFOX = 'Mozilla/5.0 (Windows NT 10.0; rv:140.0) Gecko/20100101 Firefox/140.0';

function environment(userAgent: string, video = true, audio = true): EncoderSupportEnvironment {
  return {
    userAgent,
    videoSupported: async () => ({ supported: video }),
    audioSupported: async () => ({ supported: audio })
  };
}

test('Chromium defaults to MP4 only when it can encode H.264 and AAC', async () => {
  assert.equal(await defaultExportContainer(environment(CHROME)), 'mp4');
  assert.equal(await defaultExportContainer(environment(CHROME, false)), 'webm');
  assert.equal(await defaultExportContainer(environment(CHROME, true, false)), 'webm');
  assert.equal(await defaultExportContainer(environment(FIREFOX)), 'webm');
  assert.equal(await defaultExportContainer(null), 'webm');
  const failing = { ...environment(CHROME), videoSupported: async () => Promise.reject(new TypeError('bad config')) };
  assert.equal(await defaultExportContainer(failing), 'webm');
});

test('only a container the user chose is restored', () => {
  assert.equal(savedExportContainer({}), undefined);
  assert.equal(savedExportContainer({ exportContainer: 'webm', exportCodec: 'vp9' }), undefined);
  assert.equal(savedExportContainer({ exportContainer: 'webm', exportCodec: 'vp8' }), 'webm');
  assert.equal(savedExportContainer({ exportContainer: 'mp4', exportCodec: 'avc' }), 'mp4');
  assert.equal(savedExportContainer({ exportContainer: 'webm', exportContainerChosen: true }), 'webm');
  assert.equal(savedExportContainer({ exportContainer: 'mp4', exportContainerChosen: false }), undefined);
});

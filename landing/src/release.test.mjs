import assert from 'node:assert/strict';
import { test } from 'node:test';
import { latestApk, RELEASES, REPO } from './release.mjs';

const json = (body, status = 200) => async () => new Response(typeof body === 'string' ? body : JSON.stringify(body), { status });
const apk = `${REPO}/releases/download/v9.9.9/soma-9.9.9.apk`;

test('redirects to the APK named by the manifest', async () => {
  assert.deepEqual(await latestApk(json({ apk_url: apk })), { url: apk, fresh: true });
});

test('accepts the former repository name, still used by the manifest', async () => {
  const former = 'https://github.com/Santiago1809/app-calorias/releases/download/v9.9.9/soma-9.9.9.apk';
  assert.deepEqual(await latestApk(json({ apk_url: former })), { url: former, fresh: true });
});

for (const [name, fetcher] of Object.entries({
  'network error': async () => { throw new Error('offline'); },
  'HTTP 404': json({ apk_url: apk }, 404),
  'broken JSON': json('<html>'),
  'null body': json('null'),
  'missing url': json({}),
  'non-string url': json({ apk_url: 7 }),
  'another host': json({ apk_url: 'https://evil.example/soma.apk' }),
  'look-alike host': json({ apk_url: 'https://github.com.evil.example/Santiago1809/soma/releases/download/x.apk' }),
  'another repository': json({ apk_url: 'https://github.com/x/y/releases/download/v1/a.apk' }),
  'look-alike of the former name': json({ apk_url: 'https://github.com/Santiago1809/app-calorias-evil/releases/download/v1/a.apk' }),
  'path traversal': json({ apk_url: `${REPO}/releases/download/../../../../x/y/a.apk` }),
  'not an APK': json({ apk_url: `${REPO}/releases/download/v1/latest.json` }),
})) {
  test(`falls back to the release page: ${name}`, async () => {
    assert.deepEqual(await latestApk(fetcher), { url: RELEASES, fresh: false });
  });
}

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isOutsideColombia } from './region.mjs';

const from = (country) => isOutsideColombia(new Headers(country === undefined ? {} : { 'x-vercel-ip-country': country }));

test('Colombia can download', () => assert.equal(from('CO'), false));
test('a missing or empty country does not lock the button', () => {
  assert.equal(from(undefined), false);
  assert.equal(from(''), false);
});
test('any other value is outside Colombia', () => {
  for (const country of ['DE', 'ES', 'US', 'T1', 'XX', 'co', 'CO, DE']) assert.equal(from(country), true, country);
});
test('other headers do not decide the country', () => {
  const headers = new Headers({ 'x-vercel-ip-country': 'DE', 'x-forwarded-for': '190.0.0.1', 'cf-ipcountry': 'CO' });
  assert.equal(isOutsideColombia(headers), true);
});

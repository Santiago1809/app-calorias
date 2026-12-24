import type { APIRoute } from 'astro';
import { isOutsideColombia, VARY_BY_COUNTRY } from '../region.mjs';
import { latestApk } from '../release.mjs';

export const prerender = false;

export const GET: APIRoute = async ({ request }) => {
  if (isOutsideColombia(request.headers)) {
    return new Response(null, { status: 302, headers: { Location: '/solo-colombia', 'Cache-Control': 'no-store', Vary: VARY_BY_COUNTRY } });
  }
  const { url, fresh } = await latestApk();
  return new Response(null, {
    status: 302,
    headers: {
      Location: url,
      // The CDN keeps a good answer for five minutes per country; browsers, refusals and failures are never cached.
      'Cache-Control': fresh ? 'public, max-age=0, s-maxage=300' : 'no-store',
      Vary: VARY_BY_COUNTRY,
    },
  });
};

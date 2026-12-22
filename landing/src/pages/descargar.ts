import type { APIRoute } from 'astro';
import { latestApk } from '../release.mjs';

export const prerender = false;

export const GET: APIRoute = async () => {
  const { url, fresh } = await latestApk();
  return new Response(null, {
    status: 302,
    headers: {
      Location: url,
      // The CDN keeps a good answer for five minutes; browsers and failures are never cached.
      'Cache-Control': fresh ? 'public, max-age=0, s-maxage=300' : 'no-store',
    },
  });
};

const COUNTRY_HEADER = 'x-vercel-ip-country';

/**
 * sôma is only offered in Colombia. Vercel sets this header and overwrites any value the visitor sends.
 * Without it (local development) the download stays available.
 * @param {Headers} headers
 */
export function isOutsideColombia(headers) {
  const country = headers.get(COUNTRY_HEADER);
  return Boolean(country) && country !== 'CO';
}

export const VARY_BY_COUNTRY = 'X-Vercel-IP-Country';

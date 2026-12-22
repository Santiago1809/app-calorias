export const REPO = 'https://github.com/Santiago1809/soma';
export const RELEASES = `${REPO}/releases/latest`;
// The manifest keeps the repository's former name, which apps up to 0.5.0 require. GitHub redirects it.
const APK_PREFIXES = [REPO, 'https://github.com/Santiago1809/app-calorias'].map((repo) => `${repo}/releases/download/`);
const MANIFEST = `${RELEASES}/download/latest.json`;

/**
 * APK of the current release, read from the same manifest the in-app updater uses.
 * Any problem falls back to the release page, so the button always leads somewhere useful.
 * @returns {Promise<{ url: string, fresh: boolean }>}
 */
export async function latestApk(fetcher = fetch) {
  try {
    const res = await fetcher(MANIFEST, { signal: AbortSignal.timeout(5000) });
    const url = res.ok ? (await res.json()).apk_url : undefined;
    // Never redirect outside this repository's release files.
    if (typeof url === 'string' && APK_PREFIXES.some((prefix) => url.startsWith(prefix)) && !url.includes('..') && url.endsWith('.apk')) {
      return { url, fresh: true };
    }
  } catch {
    // Network error, timeout or invalid JSON: use the fallback.
  }
  return { url: RELEASES, fresh: false };
}

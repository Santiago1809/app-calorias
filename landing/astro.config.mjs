import vercel from '@astrojs/vercel';
import { defineConfig, fontProviders } from 'astro/config';

const font = (name, file, weight, fallbacks) => ({
  provider: fontProviders.local(),
  name,
  cssVariable: file === 'syne' ? '--syne' : '--dm-sans',
  fallbacks,
  options: { variants: [{ src: [`./src/assets/fonts/${file}-latin.woff2`], weight, style: 'normal' }] },
});

export default defineConfig({
  site: 'https://aioniq-soma.vercel.app',
  adapter: vercel(),
  devToolbar: { enabled: false },
  fonts: [
    font('Syne', 'syne', '400 800', ['sans-serif']),
    font('DM Sans', 'dm-sans', '100 1000', ['sans-serif']),
  ],
});

import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://files.serevant.dev',
  compressHTML: true,
  build: { inlineStylesheets: 'auto' },
  image: { responsiveStyles: false },
});

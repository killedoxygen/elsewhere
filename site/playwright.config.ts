import { defineConfig } from '@playwright/test';

const port = 18787;
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: './tests',
  use: {
    baseURL,
    launchOptions: process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {},
  },
  webServer: {
    command: `wrangler dev --local --ip 127.0.0.1 --port ${port}`,
    url: baseURL,
  },
});

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: '*.spec.ts',
  use: {
    baseURL: 'http://127.0.0.1:5173',
    browserName: 'chromium',
    headless: true,
    // The live-input test plays the built-in beat without a click.
    launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] },
  },
  reporter: 'list',
});

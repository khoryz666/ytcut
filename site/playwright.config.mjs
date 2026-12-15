import { defineConfig, devices } from '@playwright/test';

// The tests run against the production build in dist/, served under /ytcut/
// as GitHub Pages serves it. Build it first:
//   trunk build --release --public-url /ytcut/
export default defineConfig({
  testDir: 'tests',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? 'github' : 'list',
  use: { baseURL: 'http://127.0.0.1:4173/ytcut/' },
  webServer: {
    command: 'node tests/serve.mjs 4173',
    url: 'http://127.0.0.1:4173/ytcut/',
    reuseExistingServer: !process.env.CI,
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    { name: 'phone', use: { ...devices['Pixel 7'] } },
  ],
});

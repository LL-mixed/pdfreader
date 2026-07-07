import { defineConfig, devices } from "@playwright/test";

/**
 * Playwright config for the pdfreader UI E2E suite (design.md:589-597, 765).
 *
 * The suite runs against the Vite-hosted React app, NOT the full Tauri
 * runtime: Playwright cannot drive Tauri's IPC, and we want deterministic
 * UI-behavior tests. Each test injects a mock `window.__TAURI_INTERNALS__`
 * (see e2e/mock.ts) so the `@tauri-apps/api` invoke/listen calls resolve
 * against fixture-shaped data.
 *
 * Browsers: install once with `pnpm --dir src-ui exec playwright install chromium`.
 */
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: 1,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  use: {
    baseURL: "http://localhost:4173",
    trace: "on-first-retry",
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],
  webServer: {
    command: "vite --port 4173 --strictPort",
    url: "http://localhost:4173",
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});

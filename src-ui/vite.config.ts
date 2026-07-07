import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test-setup.ts"],
    // E2E tests run under Playwright, not vitest.
    exclude: ["**/node_modules/**", "**/dist/**", "e2e/**"],
  },
});

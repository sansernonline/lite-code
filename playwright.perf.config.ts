import { defineConfig } from "@playwright/test";

// Production build served by vite preview; the normal config (dev server, e2e/) never sees these specs.
export default defineConfig({
  testDir: "e2e-perf",
  outputDir: "test-results/perf",
  timeout: 120_000,
  workers: 1,
  use: { baseURL: "http://127.0.0.1:4173" },
  webServer: {
    command: "npx vite build && npx vite preview --host 127.0.0.1 --port 4173 --strictPort",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: false,
  },
});

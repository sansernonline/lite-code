import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  outputDir: "test-results",
  // A cold Vite start can take 15-20 s for the first page on a busy machine; the 30 s default was too close.
  timeout: 60_000,
  use: { baseURL: "http://127.0.0.1:1420" },
  webServer: {
    command: "npm run dev:web",
    url: "http://127.0.0.1:1420",
    reuseExistingServer: !process.env.CI,
  },
});

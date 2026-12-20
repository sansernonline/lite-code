import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // Loopback only: the dev server must never be reachable from the network.
  // watch.ignored: src-tauri/target holds cargo build output (very large); watching it stalled the cold start of the dev server for about a minute.
  // warmup: transform the app's module graph at start-up instead of on the first page load (e2e flake).
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    warmup: { clientFiles: ["./src/main.tsx"] },
    watch: { ignored: ["**/src-tauri/**"] },
  },
  test: { include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.ts", "tests/**/*.test.ts"] },
});

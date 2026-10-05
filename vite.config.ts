import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // Loopback only: the dev server must never be reachable from the network.
  server: { host: "127.0.0.1", port: 1420, strictPort: true },
  test: { include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.ts", "tests/**/*.test.ts"] },
});

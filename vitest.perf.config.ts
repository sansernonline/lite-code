import { defineConfig } from "vitest/config";

/** Time limits, one file at a time and after the other tests. */
export default defineConfig({ test: { include: ["src/**/*.perf.ts"], fileParallelism: false } });

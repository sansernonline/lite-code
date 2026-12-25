/**
 * The one place that chooses: the Rust core in the app; `null` — the mockup's sample — in the browser
 * preview, and for `?mock=stream|big`, which the performance specs use.
 */
import { appCore } from "../core/providers/connections/tauri-client";
import { mockOptions } from "./chat/mock-stream";

export const liveCore = () => (mockOptions(globalThis.location?.search ?? "") ? null : appCore());

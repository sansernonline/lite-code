import type { Dialect } from "../connections/types";
import { anthropic } from "./anthropic";
import { google } from "./google";
import { openaiCompat } from "./openai-compat";
import type { Adapter } from "./types";

export const ADAPTERS: Record<Dialect, Adapter> = { openai_compat: openaiCompat, anthropic, google };
export { prepare } from "./turns";
export type { Capabilities } from "./turns";
export type { Adapter, Decoder } from "./types";

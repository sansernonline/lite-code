import type { Signed } from "../../schema/content";
import type { Capability } from "../registry/types";

/** The one event shape every dialect is turned into before anything is shown (FR-MDL-07). */
export type ErrorClass =
  | "bad_request"
  | "auth"
  | "quota_exhausted"
  | "context_too_long"
  | "rate_limited"
  | "server_error"
  | "timeout"
  | "stream_cut"
  | "unreachable"
  | "bad_response";

export type StopReason = "end" | "max_tokens" | "tool_use" | "paused" | "refusal" | "context_full" | "other";

export type StreamEvent =
  | ({ type: "text"; text: string } & Signed)
  | ({ type: "reasoning"; text: string; isRedacted?: boolean } & Signed)
  | ({ type: "tool_use"; callId: string; name: string; args: unknown } & Signed)
  | { type: "usage"; inputTokens: number; outputTokens: number; isEstimated: boolean }
  | { type: "warning"; message: string }
  | { type: "done"; stopReason: StopReason }
  /** The user stopped it: not a failure. */
  | { type: "cancelled" }
  | {
      type: "error";
      errorClass: ErrorClass;
      message: string;
      isRetryable: boolean;
      /** Features a refused request named, so a probe can tell "cannot" from any other bad request. */
      refusedFeatures?: Capability[];
    };

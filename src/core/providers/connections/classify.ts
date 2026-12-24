import type { ErrorClass } from "../stream/events";

const CONTEXT_TOO_LONG = /context.{0,20}(length|window)|prompt is too long|too many tokens/i;
const OUT_OF_QUOTA = /insufficient_quota|credit balance|billing/i;
// Google answers a wrong key with 400, not 401.
const BAD_KEY = /API_KEY_INVALID|API key not valid/i;

/** API-SPEC 5.6, shared by the connection test and the chat. `body` is only matched against, never kept. */
export function classifyStatus(status: number, body: string): ErrorClass {
  if (status === 401 || status === 403 || (status === 400 && BAD_KEY.test(body))) return "auth";
  if (status === 402 || (status === 429 && OUT_OF_QUOTA.test(body))) return "quota_exhausted";
  if (status === 413 || (status === 400 && CONTEXT_TOO_LONG.test(body))) return "context_too_long";
  if (status === 429) return "rate_limited";
  if (status === 408) return "timeout";
  return status >= 500 ? "server_error" : "bad_request";
}

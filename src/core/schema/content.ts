/** API-SPEC 5.3 canonical model: `Message.contentJson` holds the blocks. Provider shapes exist only in the adapters. */
import type { ContentOrigin, MessageRole } from "./message";

/** A provider's proof of its own output: sent back only to the dialect in `providerFormat`, unchanged. */
export interface Signed {
  providerFormat?: string;
  opaque?: string;
}

export type ResultState = "done" | "refused" | "failed" | "unknown";

export type ContentBlock =
  /** A file the user attached (FR-CTX-09). Stored without `text`, which is put in for one request. */
  | {
      type: "attachment";
      attachmentId: string;
      name: string;
      mime: string;
      tokens: number;
      text?: string;
      isPartial?: boolean;
    }
  | ({ type: "text"; text: string } & Signed)
  | { type: "image"; mime: string; blobId: string }
  /** `isRedacted`: `opaque` is the whole encrypted block and there is no text. */
  | ({ type: "reasoning"; text: string; isRedacted?: boolean } & Signed)
  | ({ type: "tool_use"; callId: string; name: string; args: unknown } & Signed)
  /** Every new result has a `state`; a row without one is from before and is read by its text. */
  | {
      type: "tool_result";
      callId: string;
      content: { type: "text"; text: string }[];
      state?: ResultState;
      /** Core's own refusals only: the page that helps. */
      page?: string;
    }
  | { type: "model_switch"; from: string; to: string };

export interface CanonicalMessage {
  id: string;
  role: MessageRole;
  origin: ContentOrigin;
  blocks: ContentBlock[];
}

export interface InferenceParams {
  temperature?: number;
  topP?: number;
  maxOutputTokens?: number;
  reasoningEffort?: "minimal" | "low" | "medium" | "high" | "xhigh" | "max";
  responseFormat?: { type: "text" } | { type: "json_schema"; schema: object };
}

export interface ToolDefinition {
  name: string;
  description: string;
  inputSchema: object;
}

export interface CanonicalRequest {
  system?: string;
  messages: readonly CanonicalMessage[];
  /** Base64 bytes of the images the messages refer to by `blobId`. */
  blobs?: Record<string, string>;
  tools?: ToolDefinition[];
  /** Sends earlier calls and results as labelled text, for a request that offers no tool. */
  flattenTools?: boolean;
  /** Name of a tool the model must call. */
  requiredTool?: string;
  params: InferenceParams;
}

/** The conversation as exported: the canonical fields and nothing else (FR-MDL-02). */
/** A file's name as a model reads it: one line that cannot close the label it stands in. */
export const nameForModel = (name: string) =>
  name
    .replace(/[[\]<>]/g, "")
    .replace(/[\s\p{Cc}]+/gu, " ")
    .trim();

export function toCanonicalJson(messages: readonly CanonicalMessage[]): string {
  return JSON.stringify(messages.map(({ id, role, origin, blocks }) => ({ id, role, origin, blocks })));
}

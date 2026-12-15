/**
 * Origin labels as opaque types (FR-EXEC-12, NFR-SEC-09). A plain string or outside text never type-checks as
 * `UserText`; only the core labels text as the user's (Rust `UserText`), the UI just carries what it receives.
 */
declare const userBrand: unique symbol;
declare const externalBrand: unique symbol;

export const EXTERNAL_SOURCE_KINDS = ["file", "web", "tool_result", "mcp_result", "external_agent", "hook"] as const;

export type ExternalSourceKind = (typeof EXTERNAL_SOURCE_KINDS)[number];

export interface ExternalSource {
  kind: ExternalSourceKind;
  ref: string;
}

export type UserText = string & { readonly [userBrand]: true };

export interface ExternalText {
  readonly source: ExternalSource;
  readonly text: string;
  readonly [externalBrand]: true;
}

export type TurnInput = { kind: "user"; text: UserText } | { kind: "external"; text: ExternalText };

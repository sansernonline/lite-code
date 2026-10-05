const MIN_SHOWN_LENGTH = 12;
const SHOWN_CHARS = 4;

// Same format as secret_hint in src-tauri/src/keychain/connection.rs (API-SPEC secretHint); both count code points.
export function maskSecret(secret: string): string {
  const chars = Array.from(secret);
  if (chars.length < MIN_SHOWN_LENGTH) return "[redacted]";
  return `…${chars.slice(-SHOWN_CHARS).join("")}`;
}

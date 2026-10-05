import { registerSecret } from "./redact";

export type Invoke = (cmd: string, args: Record<string, unknown>) => Promise<unknown>;

export interface SecretSet {
  hasSecret: boolean;
  secretHint: string;
}

/** The TS entry point for a key (Tauri `connection_set_secret`): registers it first so no later log line shows it. */
export async function setConnectionSecret(invoke: Invoke, connectionId: string, secret: string): Promise<SecretSet> {
  registerSecret(secret.trim());
  return (await invoke("connection_set_secret", { connectionId, secret })) as SecretSet;
}

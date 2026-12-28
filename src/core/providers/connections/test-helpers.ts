import type { ListedModel } from "./place";
import type { ProviderClient, ProviderRequest } from "./types";

export const runsHere = (...ids: string[]): ListedModel[] => ids.map((id) => ({ id, place: "here" }));
export const runsElsewhere = (...ids: string[]): ListedModel[] => ids.map((id) => ({ id, place: "elsewhere" }));

/** A client stub: no real network. `reply` decides status + body per path; `refuse` throws = unreachable. */
export function stubClient(reply: (path: string) => { status: number; body?: unknown }) {
  const calls: ProviderRequest[] = [];
  const client: ProviderClient = async (request) => {
    calls.push(request);
    const { status, body } = reply(request.path);
    return { status, body: new Response(JSON.stringify(body ?? {})).body };
  };
  return { client, calls };
}

/** Answers both connection commands: `connection_add` with a fresh id, `connection_set_secret` with the hint. */
export const stubInvoke = (secretHint: string) => async (_command: string, _args: Record<string, unknown>) => ({
  connection: { id: crypto.randomUUID() },
  hasSecret: true,
  secretHint,
});

export const refuse = (): never => {
  throw new Error("ECONNREFUSED");
};

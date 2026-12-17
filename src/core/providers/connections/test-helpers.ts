import type { FetchLike } from "./types";

export interface Call {
  url: string;
  headers: Record<string, string>;
}

/** A fetch stub: no real network. `reply` decides status + body per URL; `refuse` throws = unreachable. */
export function stubFetch(reply: (url: string) => { status: number; body?: unknown }) {
  const calls: Call[] = [];
  const fetch: FetchLike = async (url, init) => {
    calls.push({ url, headers: init?.headers ?? {} });
    const { status, body } = reply(url);
    return { status, json: async () => body };
  };
  return { fetch, calls };
}

export const refuse = (): never => {
  throw new Error("ECONNREFUSED");
};

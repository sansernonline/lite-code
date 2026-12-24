// Test only: a provider stand-in on 127.0.0.1 with a random port. The app itself never listens (CON-07).
import { createServer } from "node:http";
import type { IncomingHttpHeaders } from "node:http";
import type { AddressInfo } from "node:net";

export interface SeenRequest {
  path: string;
  headers: IncomingHttpHeaders;
  body: any;
}
export interface Reply {
  status?: number;
  json?: unknown;
  frames?: string[];
  /** Drop the socket after the frames, as a lost network does. */
  isCut?: boolean;
  /** Send the frames and stay silent. */
  isOpen?: boolean;
  headers?: Record<string, string>;
}

export async function startMock(reply: (request: SeenRequest) => Reply) {
  const requests: SeenRequest[] = [];
  const server = createServer(async (req, res) => {
    let raw = "";
    for await (const chunk of req) raw += chunk;
    const seen = { path: req.url ?? "", headers: req.headers, body: raw ? JSON.parse(raw) : undefined };
    requests.push(seen);
    const { status = 200, json, frames, isCut, isOpen, headers } = reply(seen);
    const type = frames ? "text/event-stream" : "application/json";
    res.writeHead(status, { "content-type": type, ...headers });
    if (!frames) return void res.end(JSON.stringify(json));
    for (const frame of frames) res.write(frame);
    if (isCut) setTimeout(() => res.socket?.destroy(), 30);
    else if (!isOpen) res.end();
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    requests,
    close: () =>
      new Promise<void>((resolve) => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}
export type Mock = Awaited<ReturnType<typeof startMock>>;

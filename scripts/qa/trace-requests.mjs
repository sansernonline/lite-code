// Reads the *.network lines of a Playwright trace on stdin; prints status, time, address and error of each request.
import { createInterface } from "node:readline";

for await (const line of createInterface({ input: process.stdin })) {
  const { snapshot } = JSON.parse(line);
  if (!snapshot) continue;
  const { request, response, time } = snapshot;
  console.log(response.status, `${Math.round(time)} ms`, new URL(request.url).pathname, response._failureText ?? "");
}

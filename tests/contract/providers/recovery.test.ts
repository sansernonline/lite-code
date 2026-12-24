import { afterEach, describe, expect, it } from "vitest";
import { DIALECTS } from "../../../src/core/providers/connections/types";
import type { ProviderClient } from "../../../src/core/providers/connections/types";
import { createAnswer, resumeChat } from "../../../src/core/providers/stream/answer";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { answerFrames, ask, collect, targetFor, textOf, WIRE } from "./fixtures";
import { startMock } from "./mock-server";
import type { Mock } from "./mock-server";
import { nodeClient } from "./node-client";

const CUT_MESSAGE = "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้ กด “ลองต่อ” หรือสลับเส้นทาง";
const tokens = (from: number, to: number) => Array.from({ length: to - from }, (_, i) => `token${from + i} `);
const first = tokens(0, 50).join("");
const whole = tokens(0, 80).join("");

const client = nodeClient();
let mock: Mock;
afterEach(() => mock?.close());

describe.each(DIALECTS)("cut stream: %s", (dialect) => {
  const cutThen = async (continuation: string[]) => {
    let calls = 0;
    mock = await startMock(() =>
      ++calls === 1
        ? { frames: WIRE[dialect].text(tokens(0, 50)), isCut: true }
        : { frames: answerFrames(dialect, continuation) },
    );
    const answer = createAnswer();
    for await (const event of streamChat(targetFor(dialect, mock.url), ask("long"), { client })) answer.apply(event);
    return answer;
  };

  it("FR-MDL-07_TC-MDL-026_keeps_the_50_tokens_and_offers_to_continue", async () => {
    const answer = await cutThen([]);

    expect(answer.text).toBe(first);
    expect(answer.status).toBe("partial");
    expect(answer.error).toMatchObject({ errorClass: "stream_cut", message: CUT_MESSAGE });
    expect(answer.canResume).toBe(true);
    expect(mock.requests).toHaveLength(1);
  });

  it.each([
    ["only the rest", tokens(50, 80)],
    ["the tail again", tokens(45, 80)],
    ["everything again", tokens(0, 80)],
  ])("NFR-REL-02_TC-NFR-052_resume_with_%s_gives_the_whole_text_once", async (_, continuation) => {
    const answer = await cutThen(continuation);

    for await (const event of resumeChat(targetFor(dialect, mock.url), ask("long"), answer.text, { client }))
      answer.apply(event);

    expect(answer.text).toBe(whole);
    expect(answer.status).toBe("complete");
    expect(JSON.stringify(mock.requests[1].body)).toContain("token49");
  });
});

describe("NFR-REL-02 lost connection", () => {
  it("NFR-REL-02_TC-NFR-012_keeps_the_text_tells_the_user_and_continues_after_reconnect", async () => {
    let isDown = true;
    mock = await startMock(() =>
      isDown
        ? { frames: WIRE.openai_compat.text(["half "]), isCut: true }
        : { frames: answerFrames("openai_compat", ["rest"]) },
    );
    const target = targetFor("openai_compat", mock.url);
    const answer = createAnswer();
    for await (const event of streamChat(target, ask("q"), { client })) answer.apply(event);
    isDown = false;

    const events = await collect(resumeChat(target, ask("q"), answer.text, { client }));

    expect(answer.error?.message).toBe(CUT_MESSAGE);
    expect(textOf(events)).toBe("rest");
  });

  it("NFR-REL-02_silence_longer_than_the_idle_limit_ends_as_a_cut", async () => {
    const stalled: ProviderClient = async ({ signal }) => ({
      status: 200,
      body: new ReadableStream<Uint8Array>({
        start(controller) {
          controller.enqueue(new TextEncoder().encode(WIRE.openai_compat.text(["a"])[0]));
          signal!.addEventListener("abort", () => controller.error(new Error("aborted")));
        },
      }),
    });

    const events = await collect(
      streamChat(targetFor("openai_compat", "http://127.0.0.1:1"), ask("q"), { client: stalled, idleTimeoutMs: 20 }),
    );

    expect(textOf(events)).toBe("a");
    expect(events.at(-1)).toMatchObject({ errorClass: "stream_cut" });
  });
});

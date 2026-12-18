import { useEffect, type Dispatch, type SetStateAction } from "react";
import type { ChatMessage } from "./Message";

// Test-only mock data for the performance specs, switched on by ?mock=stream | ?mock=big (&streams=N).
// TC-NFR-042: 8,000 tokens; TC-NFR-043: 10,000 chats (kept here as 10,000 messages, no database in the web build yet).
export type MockOptions = { kind: "stream" | "big"; streams: number };

const HISTORY_MESSAGES = 100;
const BIG_MESSAGES = 10_000;
const STREAM_TOKENS = 8_000;
const WORDS = "streaming reply with some English words และข้อความภาษาไทยปนกัน ".split(" ");
const TOKENS_PER_CHUNK = 100;
const CHUNK_MS = 50;

export function mockOptions(search = window.location.search): MockOptions | null {
  const params = new URLSearchParams(search);
  const kind = params.get("mock");
  if (kind !== "stream" && kind !== "big") return null;
  return { kind, streams: Math.max(1, Number(params.get("streams")) || 1) };
}

const sentence = (i: number) => `ข้อความทดสอบที่ ${i} สำหรับวัดอัตราเฟรมของหน้าแชต `.repeat(3);

export function mockMessages({ kind, streams }: MockOptions): ChatMessage[] {
  const count = kind === "big" ? BIG_MESSAGES : HISTORY_MESSAGES;
  const history = Array.from({ length: count }, (_, i): ChatMessage => {
    const id = `h${i}`;
    if (i % 2 === 0) return { id, kind: "me", time: "14:00", text: sentence(i) };
    const usage = { tokensIn: 100, tokensOut: 100, estimated: false, ttftMs: 400, totalMs: 1000, costUsdMicros: 1000 };
    return { id, kind: "ai", time: "14:00", modelLabel: "Mock", status: "complete", usage, text: sentence(i) };
  });
  const usage = { tokensIn: 100, tokensOut: 0, estimated: true, ttftMs: 400, totalMs: 1000, costUsdMicros: 0 };
  const open = Array.from({ length: kind === "stream" ? streams : 0 }, (_, i): ChatMessage => {
    return { id: `s${i}`, kind: "ai", time: "14:00", modelLabel: "Mock", status: "complete", usage, text: "" };
  });
  return [...history, ...open];
}

declare global {
  interface Window {
    __mockStream?: { start: () => void; done: boolean };
  }
}

// Exposes window.__mockStream.start(); each stream message then grows by TOKENS_PER_CHUNK every CHUNK_MS until STREAM_TOKENS.
export function useMockStream(options: MockOptions | null, setMessages: Dispatch<SetStateAction<ChatMessage[]>>) {
  useEffect(() => {
    if (options?.kind !== "stream") return;
    let timer = 0;
    const state = { start: () => {}, done: false };
    state.start = () => {
      let sent = 0;
      timer = window.setInterval(() => {
        sent += TOKENS_PER_CHUNK;
        const chunk =
          Array.from({ length: TOKENS_PER_CHUNK }, (_, i) => WORDS[(sent + i) % WORDS.length]).join(" ") + "\n\n";
        setMessages((all) =>
          all.map((m) => (m.id.startsWith("s") && m.kind === "ai" ? { ...m, text: m.text + chunk } : m)),
        );
        if (sent < STREAM_TOKENS) return;
        window.clearInterval(timer);
        state.done = true;
      }, CHUNK_MS);
    };
    window.__mockStream = state;
    return () => window.clearInterval(timer);
  }, [options, setMessages]);
}

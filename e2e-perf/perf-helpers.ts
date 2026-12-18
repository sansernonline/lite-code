import type { Page } from "@playwright/test";

export const JANK_MS = 100;
export const MIN_FPS = 60;
export const MAX_READY_MS = 3000;

type Frames = { fps: number; p95Ms: number; maxMs: number; frames: number };

declare global {
  interface Window {
    __frames?: { times: number[]; running: boolean };
    __readyAt?: number;
  }
}

export async function startFrames(page: Page) {
  await page.evaluate(() => {
    const rec = { times: [] as number[], running: true };
    const tick = (t: number) => {
      rec.times.push(t);
      if (rec.running) requestAnimationFrame(tick);
    };
    window.__frames = rec;
    requestAnimationFrame(tick);
  });
}

export async function stopFrames(page: Page): Promise<Frames> {
  const times = await page.evaluate(() => {
    window.__frames!.running = false;
    return window.__frames!.times;
  });
  const deltas = times
    .slice(1)
    .map((t, i) => t - times[i])
    .sort((a, b) => a - b);
  const mean = deltas.reduce((a, b) => a + b, 0) / deltas.length;
  const round = (n: number) => Math.round(n * 10) / 10;
  return {
    fps: round(1000 / mean),
    p95Ms: round(deltas[Math.floor(deltas.length * 0.95)]),
    maxMs: round(deltas[deltas.length - 1]),
    frames: times.length,
  };
}

// Scrolls the chat thread up and down for durationMs, one step per animation frame.
export async function scrollThread(page: Page, durationMs: number) {
  await page.evaluate(async (ms) => {
    const thread = document.querySelector(".thread")!;
    const step = 40;
    let dir = -1;
    const end = performance.now() + ms;
    await new Promise<void>((resolve) => {
      const tick = () => {
        if (performance.now() >= end) return resolve();
        thread.scrollTop += dir * step;
        if (thread.scrollTop <= 0 || thread.scrollTop + thread.clientHeight >= thread.scrollHeight) dir = -dir;
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
  }, durationMs);
}

// Ready = rail and chat section are in the DOM and one more frame has been painted (time since navigation start).
export async function installReadyProbe(page: Page) {
  await page.addInitScript(() => {
    const poll = () => {
      const isUp = document.querySelector('nav[aria-label="เมนูหลัก"]') && document.querySelector("section.chat");
      if (!isUp) return requestAnimationFrame(poll);
      requestAnimationFrame(() => (window.__readyAt = performance.now()));
    };
    requestAnimationFrame(poll);
  });
}

export async function readyMs(page: Page, url: string): Promise<number> {
  await page.goto(url);
  await page.waitForFunction(() => window.__readyAt !== undefined);
  return Math.round(await page.evaluate(() => window.__readyAt!));
}

export const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

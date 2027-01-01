/** Opens the app at its first page. */
import { expect, type Page } from "@playwright/test";

/**
 * Chromium drops every request in flight, to this machine too, when one of its network cards comes or
 * goes (Docker, WSL, a VPN). The app's files are then missing and the page stays blank.
 */
const CUT = /ERR_(NETWORK_CHANGED|INTERNET_DISCONNECTED)/;
const MAX_OPENINGS = 3;
const SETTLE_MS = 1_000;

export const isNetworkCut = (error: string) => CUT.test(error);

/** Opens again only after such a cut; any other way of not starting fails the test. */
export async function openHome(page: Page, timeout = 20_000) {
  const open = async () => {
    await page.goto("/");
    // A busy machine is slow to start.
    await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible({ timeout });
  };
  for (let opening = 1; opening < MAX_OPENINGS; opening++) {
    const cut = new Promise<"cut">((resolve) =>
      page.on("requestfailed", (request) => {
        if (isNetworkCut(request.failure()?.errorText ?? "")) resolve("cut");
      }),
    );
    const opened = open();
    // Opening again ends this one with an error that no longer matters.
    opened.catch(() => {});
    if ((await Promise.race([opened, cut])) !== "cut") return;
    // One cut fails many files, one after another: without this pause the last of them would count as a new cut.
    await page.waitForTimeout(SETTLE_MS);
  }
  await open();
}

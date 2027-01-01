import { expect, test } from "@playwright/test";
import { isNetworkCut, openHome } from "./open-home";

test("opens_again_when_the_machines_network_is_cut_while_the_app_loads", async ({ page }) => {
  let asked = 0;
  await page.route("**/Shell.tsx*", (route) =>
    ++asked === 1 ? route.abort("internetdisconnected") : route.continue(),
  );
  await openHome(page);
  expect(asked).toBe(2);
});

test("gives_up_after_three_openings", async ({ page }) => {
  let openings = 0;
  page.on("request", (request) => {
    if (request.isNavigationRequest()) openings++;
  });
  await page.route("**/Shell.tsx*", (route) => route.abort("internetdisconnected"));
  await expect(openHome(page, 5_000)).rejects.toThrow();
  expect(openings).toBe(3);
});

test("a_file_of_the_app_that_fails_otherwise_is_not_opened_again", async ({ page }) => {
  let openings = 0;
  page.on("request", (request) => {
    if (request.isNavigationRequest()) openings++;
  });
  await page.route("**/Shell.tsx*", (route) => route.abort("failed"));
  await expect(openHome(page, 5_000)).rejects.toThrow();
  expect(openings).toBe(1);
});

test("only_a_network_cut_counts_as_one", () => {
  // Playwright cannot make a request fail with ERR_NETWORK_CHANGED, the one seen on a real machine.
  expect(isNetworkCut("net::ERR_NETWORK_CHANGED")).toBe(true);
  expect(isNetworkCut("net::ERR_INTERNET_DISCONNECTED")).toBe(true);
  expect(isNetworkCut("net::ERR_FAILED")).toBe(false);
  expect(isNetworkCut("net::ERR_ABORTED")).toBe(false);
});

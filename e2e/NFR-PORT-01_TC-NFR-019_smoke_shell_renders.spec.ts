import { expect, test } from "@playwright/test";

// Graphite default palette (mockup r8-palettes.css); runs in Chromium, the native WebView needs its own run per OS.
const GRAPHITE = { paper: "rgb(18, 18, 18)", ink: "rgb(228, 228, 228)", accent: "rgb(151, 190, 255)" };

test.use({ colorScheme: "dark" }); // theme follows the system (D84), so the Graphite check pins it

test("NFR-PORT-01_TC-NFR-019_smoke_shell_renders", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByRole("heading", { name: "Lite Code" })).toBeVisible();
  const resolved = await page.evaluate(() => {
    const colourOf = (token: string) => {
      const probe = document.createElement("i");
      probe.style.backgroundColor = `var(--${token})`;
      document.body.append(probe);
      return getComputedStyle(probe).backgroundColor;
    };
    return {
      paper: colourOf("paper"),
      ink: colourOf("ink"),
      accent: colourOf("accent"),
      body: getComputedStyle(document.body).backgroundColor,
      heading: getComputedStyle(document.querySelector("h1")!).color,
    };
  });
  expect(resolved).toEqual({ ...GRAPHITE, body: GRAPHITE.paper, heading: GRAPHITE.ink });
});

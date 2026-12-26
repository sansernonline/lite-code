/** The app looks like mockup round 23: computed styles of matching parts, and readable text, in both themes. */
import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";
import { toolCore } from "./tool-core";
import { measure, PARTS } from "./mockup-parts.mjs";
import mockup from "./mockup-styles.json" with { type: "json" };

test.use({ viewport: { width: 1440, height: 900 }, reducedMotion: "reduce" });

const goTo = async (page: Page, label: string) => {
  await page.keyboard.press("ControlOrMeta+k");
  const menu = page.getByRole("dialog", { name: "หน้าทั้งหมด" });
  await menu.getByRole("searchbox").fill(label);
  await menu.getByRole("searchbox").press("Enter");
  await expect(menu).toBeHidden();
};

type View = [view: string, open: (page: Page) => Promise<void>];

// The browser preview shows the mockup's sample data.
const PREVIEW: View[] = [
  ["home", async (page) => void (await page.goto("/"))],
  [
    "thread",
    async (page) => {
      await rail(page).getByRole("region", { name: "ปักหมุด" }).getByText("ย้าย billing service ไป Rust").click();
    },
  ],
  ["ask", (page) => goTo(page, "คำขอที่รออนุมัติ")],
  ["settings", (page) => goTo(page, "ตั้งค่าทั่วไป")],
  ["legend", (page) => goTo(page, "ความหมาย")],
];

// Connections and history hold data only in the app.
const APP: View[] = [
  [
    "conn",
    async (page) => {
      await fakeCore(page);
      await addOllama(page);
    },
  ],
  ["dialog", async (page) => void (await page.getByRole("button", { name: "ตั้งค่าการเชื่อมต่อเอง" }).click())],
  [
    "hist",
    async (page) => {
      await page.getByRole("dialog").getByRole("button", { name: "ยกเลิก" }).click();
      await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
      await input(page).fill("ทักทายหน่อย");
      await send(page).click();
      await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
      await goTo(page, "ประวัติงาน");
      await expect(page.getByRole("row", { name: /llama3/ })).toBeVisible();
    },
  ],
];

/** WCAG contrast of every visible text on the page; returns what is under 4.5 (3 for large text). */
const unreadable = () => {
  type Rgba = [number, number, number, number];
  const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
  const parse = (colour: string): Rgba => {
    canvas.clearRect(0, 0, 1, 1);
    canvas.fillStyle = colour;
    canvas.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = canvas.getImageData(0, 0, 1, 1).data;
    return [r, g, b, a / 255];
  };
  const over = (top: Rgba, under: Rgba): Rgba => {
    const mix = (i: number) => top[i] * top[3] + under[i] * (1 - top[3]);
    return [mix(0), mix(1), mix(2), 1];
  };
  const luminance = ([r, g, b]: Rgba) => {
    const linear = (v: number) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);
    return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  };
  const ratio = (a: Rgba, b: Rgba) => {
    const [high, low] = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (high + 0.05) / (low + 0.05);
  };
  const gradientStops = (image: string) => image.match(/rgba?\([^)]*\)/g)?.map(parse) ?? [];
  /** The colours that can lie behind the element: more than one on a gradient. */
  const backgrounds = (element: Element): Rgba[] => {
    const chain: CSSStyleDeclaration[] = [];
    for (let e: Element | null = element; e; e = e.parentElement) chain.push(getComputedStyle(e));
    let colours: Rgba[] = [parse(getComputedStyle(document.body).backgroundColor)];
    for (const style of chain.reverse()) {
      const layer = parse(style.backgroundColor);
      colours = colours.map((under) => over(layer, under));
      const stops = style.backgroundClip === "text" ? [] : gradientStops(style.backgroundImage);
      if (stops.length) colours = stops.flatMap((stop) => colours.map((under) => over(stop, under)));
    }
    return colours;
  };

  const found: string[] = [];
  for (const element of document.querySelectorAll<HTMLElement>("body *")) {
    const text = [...element.childNodes].find((n) => n.nodeType === Node.TEXT_NODE && n.textContent?.trim());
    const isShown = element.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    if (!text || !isShown || element.closest(".vh, svg, select, [aria-disabled='true']")) continue;
    const style = getComputedStyle(element);
    const size = parseFloat(style.fontSize);
    const isLarge = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
    const colours = style.backgroundClip === "text" ? gradientStops(style.backgroundImage) : [parse(style.color)];
    const worst = Math.min(...backgrounds(element).flatMap((bg) => colours.map((c) => ratio(over(c, bg), bg))));
    if (worst < (isLarge ? 3 : 4.5))
      found.push(`${element.className} "${text.textContent!.trim()}" ${worst.toFixed(2)}`);
  }
  return [...new Set(found)];
};

const TOOLS: View[] = [
  [
    "tools",
    async (page) => {
      await toolCore(page);
      await input(page).fill("ทักทายหน่อย");
      await send(page).click();
      await expect(thread(page)).toContainText("สวัสดีครับ");
      await page.getByRole("button", { name: "แผงภาพรวม", exact: true }).click();
      await page.getByRole("button", { name: "รายละเอียด", exact: true }).click();
      await page.getByText("เครื่องมือของแชตนี้").click();
    },
  ],
  ["files", (page) => goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์")],
  [
    "noask",
    async (page) => {
      await goTo(page, "กฎอนุญาตคำสั่ง");
      await page.getByRole("button", { name: "เพิ่มรายการ" }).click();
    },
  ],
  [
    "grant",
    async (page) => {
      await page.getByRole("dialog").getByRole("button", { name: "ปิด" }).click();
      await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");
      await page.locator(".pghead").getByRole("button", { name: "ให้สิทธิ์โฟลเดอร์" }).click();
    },
  ],
];

async function checkViews(page: Page, views: View[], theme: "light" | "dark") {
  // One deliberate difference: white text on the mockup's dark #3B6FF0 is 4.45:1, so the app starts a shade darker.
  const expected: Record<string, object> = JSON.parse(
    JSON.stringify(mockup[theme]).replaceAll("rgb(59, 111, 240)", "rgb(58, 108, 235)"),
  );
  for (const [view, open] of views) {
    await open(page);
    const parts = PARTS.filter((p) => p[1] === view).map(
      ([name, , mockSelector, appSelector, props]) => [name, appSelector ?? mockSelector, props] as const,
    );
    const app = await page.evaluate(measure, parts);
    for (const [name] of parts) expect.soft(app[name], `${theme} ${view} ${name}`).toEqual(expected[name]);
    expect.soft(await page.evaluate(unreadable), `${theme} ${view} contrast`).toEqual([]);
  }
}

test("FR-UI-17_TC-UI-017_history_says_its_amounts_are_estimates_at_the_rate_set", async ({ page }) => {
  for (const [, open] of APP) await open(page);
  await expect(page.getByRole("note")).toContainText("ค่าประมาณ แปลงที่อัตรา 1 USD");
});

test("FR-UI-01_TC-UI-003_page_tabs_keep_the_focus_and_follow_the_arrow_keys", async ({ page }) => {
  await page.goto("/");
  await expect(rail(page)).toBeVisible(); // the shortcut works once the app is drawn
  await goTo(page, "ตั้งค่าทั่วไป");
  const tab = (name: string) => page.getByRole("tab", { name, exact: true });

  await tab("ตั้งค่าทั่วไป").focus();
  await page.keyboard.press("ArrowRight");
  await expect(tab("Mini Brain")).toBeFocused();
  await expect(tab("Mini Brain")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowRight");
  await expect(tab("ตั้งค่าทั่วไป")).toBeFocused();
});

for (const theme of ["light", "dark"] as const) {
  test.describe(theme, () => {
    test.use({ colorScheme: theme });

    test(`FR-UI-03_TC-UI-003_${theme}_preview_pages_match_the_mockup_and_stay_readable`, async ({ page }) => {
      await checkViews(page, PREVIEW, theme);
    });

    test(`FR-UI-03_TC-UI-003_${theme}_app_pages_match_the_mockup_and_stay_readable`, async ({ page }) => {
      await checkViews(page, APP, theme);
    });

    test(`FR-UI-03_TC-UI-003_${theme}_tool_screens_match_the_mockup_and_stay_readable`, async ({ page }) => {
      await checkViews(page, TOOLS, theme);
    });
  });
}

import { expect, test, type Page } from "@playwright/test";
import { STATUS_CATALOG } from "../src/core/status";

const STATUSES = Object.values(STATUS_CATALOG);
const DEUTERANOPIA = "0.625 0.375 0 0 0  0.7 0.3 0 0 0  0 0.3 0.7 0 0  0 0 0 1 0";

const openLegend = async (page: Page) => {
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("button", { name: "ความหมายของจุดสถานะ" }).click();
  await expect(page.getByRole("heading", { name: "ความหมายของจุดสถานะ" })).toBeVisible();
};
const legendRow = (page: Page, status: string) => page.locator(`.legend tr[data-status="${status}"]`);
const animationNames = (page: Page, selector: string) =>
  page
    .locator(selector)
    .evaluateAll((els) =>
      els.map((el) => [el.closest("[data-status]")?.getAttribute("data-status"), getComputedStyle(el).animationName]),
    );
const markSignature = (page: Page) =>
  page.locator(".legend tbody .st").evaluateAll((els) =>
    els.map((el) => ({
      status: el.getAttribute("data-status"),
      shape: el.querySelector("svg")?.innerHTML,
      label: el.textContent,
    })),
  );

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "เมนูหลัก" })).toBeVisible();
  await openLegend(page);
});

test("FR-STAT-01_TC-STAT-001_legend_lists_every_catalogue_status_and_rail_uses_same_marks", async ({ page }) => {
  await expect(page.locator(".legend tbody tr")).toHaveCount(STATUSES.length);
  for (const def of STATUSES) {
    const mark = legendRow(page, def.name).locator(".st");
    await expect(mark).toContainText(def.label);
    await expect(mark.locator("svg")).toBeVisible();
    await expect(mark).toHaveCSS(
      "color",
      await mark.evaluate((el, t) => {
        const probe = document.createElement("i");
        probe.style.color = `var(--${t})`;
        document.body.append(probe);
        const c = getComputedStyle(probe).color;
        probe.remove();
        return c;
      }, def.colorToken),
    );
  }

  await page.getByRole("button", { name: "ตั้งค่า", exact: true }).click();
  const railMarks = await page
    .locator(".ag-row .st")
    .evaluateAll((els) => els.map((el) => [el.getAttribute("data-status"), el.querySelector("svg")?.innerHTML]));
  await openLegend(page);
  for (const [status, svg] of railMarks) {
    expect(await legendRow(page, status!).locator("svg").innerHTML()).toBe(svg);
  }
});

test("FR-STAT-03_TC-STAT-003_only_working_statuses_animate", async ({ page }) => {
  const names = await animationNames(page, ".legend tbody .st svg");

  for (const [status, name] of names) {
    const isMoving = status === "running" || status === "brain_processing";
    expect(name !== "none", `${status} animation ${name}`).toBe(isMoving);
  }
});

test("FR-STAT-10_TC-STAT-010_026_reduced_motion_stops_animation_and_marks_stay_distinct", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });

  const names = await animationNames(page, ".legend tbody .st svg");
  expect(names.every(([, name]) => name === "none")).toBe(true);
  const marks = await markSignature(page);
  expect(new Set(marks.map((m) => m.shape)).size).toBe(STATUSES.length);

  await page.emulateMedia({ reducedMotion: "no-preference" });
  const again = await animationNames(page, ".legend tbody .st svg");
  expect(again.filter(([, name]) => name !== "none")).toHaveLength(2);
});

for (const [name, css] of [
  ["greyscale", "grayscale(1)"],
  ["red-green colour blind", "url(#deuteranopia)"],
] as const) {
  test(`FR-STAT-02_TC-STAT-002_018_${name.replace(/\W+/g, "_")}_every_pair_differs_by_shape_or_label`, async ({
    page,
  }) => {
    await page.evaluate(
      ([matrix, filter]) => {
        document.body.insertAdjacentHTML(
          "beforeend",
          `<svg width="0" height="0"><filter id="deuteranopia"><feColorMatrix type="matrix" values="${matrix}"/></filter></svg>`,
        );
        document.querySelector<HTMLElement>(".legend")!.style.filter = filter;
      },
      [DEUTERANOPIA, css],
    );
    await expect(page.locator(".legend")).toHaveCSS("filter", /.+/);
    const marks = await markSignature(page);

    for (const [i, a] of marks.entries()) {
      for (const b of marks.slice(i + 1)) {
        expect(a.shape !== b.shape || a.label !== b.label, `${a.status} vs ${b.status}`).toBe(true);
      }
    }
    const unseen = marks.find((m) => m.status === "done_unseen");
    const failed = marks.find((m) => m.status === "failed");
    expect(unseen?.shape).not.toBe(failed?.shape);
  });
}

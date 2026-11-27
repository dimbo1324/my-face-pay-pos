import { expect, type Page, test } from "@playwright/test";
import { mockMinimalBackend, mockOfflineBackend, WORKSPACE_IDS } from "./mockBackend";

function slide(page: Page, id: string) {
  return page.locator(`section[data-slide-id="${id}"]`);
}

async function expectActive(page: Page, id: string): Promise<void> {
  await expect(slide(page, id)).not.toHaveAttribute("aria-hidden", "true");
  for (const other of WORKSPACE_IDS.filter((candidate) => candidate !== id)) {
    await expect(slide(page, other)).toHaveAttribute("aria-hidden", "true");
  }
}

async function openConsole(page: Page): Promise<void> {
  await page.addInitScript(() => globalThis.localStorage.clear());
  await mockMinimalBackend(page);
  await page.goto("/");
  await expect(slide(page, "overview")).toBeVisible();
}

test.describe("orbital ring navigation", () => {
  test.beforeEach(async ({ page }) => {
    await openConsole(page);
  });

  test("starts on the overview workspace", async ({ page }) => {
    await expectActive(page, "overview");
    await expect(page.locator("footer nav button[aria-current='page']")).toContainText("01");
  });

  test("arrow right walks the ring and wraps from the last workspace to the first", async ({
    page,
  }) => {
    for (const id of [...WORKSPACE_IDS.slice(1), "overview"]) {
      await page.keyboard.press("ArrowRight");
      await expectActive(page, id);
    }
  });

  test("arrow left wraps from the first workspace to the last", async ({ page }) => {
    await page.keyboard.press("ArrowLeft");
    await expectActive(page, "cli");
  });

  test("number keys jump straight to a workspace", async ({ page }) => {
    await page.keyboard.press("4");
    await expectActive(page, "fleet");
    await page.keyboard.press("2");
    await expectActive(page, "logs");
  });

  test("dock buttons and side wings navigate", async ({ page }) => {
    await page.locator("footer nav button", { hasText: "03" }).click();
    await expectActive(page, "pipeline");

    await page.getByRole("button", { name: "Next workspace" }).click();
    await expectActive(page, "fleet");

    await page.getByRole("button", { name: "Previous workspace" }).click();
    await expectActive(page, "pipeline");
  });

  test("the map opens with M, closes with Escape and navigates on a card click", async ({
    page,
  }) => {
    await page.keyboard.press("m");
    const map = page.getByRole("dialog", { name: "Orbital Workspace Map" });
    await expect(map).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(map).toBeHidden();

    await page.keyboard.press("m");
    await map.getByRole("button", { name: /05/ }).click();
    await expect(map).toBeHidden();
    await expectActive(page, "cli");
  });

  test("typing digits into a text field does not switch workspaces", async ({ page }) => {
    await page.keyboard.press("Control+k");
    const palette = page.getByRole("dialog", { name: "Commands" });
    await expect(palette).toBeVisible();

    await page.keyboard.type("3 4");
    await expectActive(page, "overview");

    await page.keyboard.press("Escape");
    await expect(palette).toBeHidden();
  });

  test("inactive workspaces are inert and hidden", async ({ page }) => {
    await page.keyboard.press("2");
    await expectActive(page, "logs");

    await expect(slide(page, "overview")).toHaveJSProperty("inert", true);
    await expect(slide(page, "overview")).toBeHidden();
  });
});

test.describe("maximise", () => {
  test.beforeEach(async ({ page }) => {
    await openConsole(page);
  });

  test("the dock button maximises the workspace and the dock restores it from the bottom edge", async ({
    page,
  }) => {
    const root = page.locator("[data-maximized]");

    await page.getByTestId("maximize-workspace").click();
    await expect(root).toHaveAttribute("data-maximized", "true");
    await page.mouse.move(200, 300);
    await expect(page.locator(".orbital-fold-bottom")).toHaveAttribute("data-open", "false", {
      timeout: 3000,
    });

    const viewport = page.viewportSize();
    await page.mouse.move(200, (viewport?.height ?? 800) - 4);
    await expect(page.locator(".orbital-fold-bottom")).toHaveAttribute("data-open", "true");
    await expect(page.getByTestId("restore-workspace")).toBeVisible();

    await page.getByTestId("restore-workspace").click();
    await expect(root).toHaveAttribute("data-maximized", "false");
    await expect(page.locator("footer")).toBeVisible();
  });

  test("F toggles the maximised workspace and Escape restores it", async ({ page }) => {
    const root = page.locator("[data-maximized]");

    await page.keyboard.press("f");
    await expect(root).toHaveAttribute("data-maximized", "true");
    await page.waitForTimeout(400);
    const box = await slide(page, "overview").boundingBox();
    const viewport = page.viewportSize();
    expect(box && viewport && box.height > viewport.height * 0.95).toBe(true);

    await page.keyboard.press("Escape");
    await expect(root).toHaveAttribute("data-maximized", "false");

    await page.keyboard.press("f");
    await page.keyboard.press("f");
    await expect(root).toHaveAttribute("data-maximized", "false");
  });
});

test.describe("pinned bars", () => {
  test.beforeEach(async ({ page }) => {
    await openConsole(page);
  });

  test("unpinned bars hide after a scroll and come back at the top edge", async ({ page }) => {
    await page.getByTestId("pin-bars").click();
    await page.mouse.move(400, 400);
    await page
      .getByTestId("overview-scroll")
      .evaluate((el) => el.dispatchEvent(new Event("scroll", { bubbles: false })));

    await expect(page.locator(".orbital-fold-top")).toHaveAttribute("data-open", "false", {
      timeout: 5000,
    });
    await expect(page.locator(".orbital-fold-bottom")).toHaveAttribute("data-open", "false");

    await page.mouse.move(400, 4);
    await expect(page.locator(".orbital-fold-top")).toHaveAttribute("data-open", "true");
    await expect(page.locator(".orbital-fold-bottom")).toHaveAttribute("data-open", "true");
  });
});

test.describe("layout", () => {
  for (const viewport of [
    { width: 1440, height: 900 },
    { width: 1280, height: 720 },
  ]) {
    test(`the active workspace fits between the top bar and the dock at ${viewport.width}x${viewport.height}`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      await openConsole(page);

      for (const [index, id] of WORKSPACE_IDS.entries()) {
        await page.keyboard.press(String(index + 1));
        await expectActive(page, id);
        await page.waitForTimeout(500);

        const box = await slide(page, id).boundingBox();
        const dock = await page.locator("footer").boundingBox();
        const header = await page.locator("header").first().boundingBox();
        expect(box, `${id} has a box`).not.toBeNull();
        expect(dock).not.toBeNull();
        expect(header).not.toBeNull();
        if (!box || !dock || !header) return;

        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
        expect(box.y).toBeGreaterThanOrEqual(header.y + header.height);
        expect(box.y + box.height).toBeLessThanOrEqual(dock.y + 1);
        expect(box.height).toBeGreaterThan(viewport.height * 0.6);
      }
    });
  }
});

test.describe("preferences", () => {
  test.beforeEach(async ({ page }) => {
    await openConsole(page);
  });

  test("switching the language translates the shell", async ({ page }) => {
    await page.getByRole("button", { name: "RU", exact: true }).click();

    await expect(page.getByRole("button", { name: "Сменить тему" })).toBeVisible();
  });

  test("the theme toggle flips between dark and light", async ({ page }) => {
    const html = page.locator("html");
    const before = await html.getAttribute("data-mode");

    await page.getByRole("button", { name: "Switch theme" }).click();

    await expect(html).not.toHaveAttribute("data-mode", before ?? "");
  });
});

test("the shell renders and navigates with the backend offline", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  await page.addInitScript(() => globalThis.localStorage.clear());
  await mockOfflineBackend(page);

  await page.goto("/");
  await expect(slide(page, "overview")).toBeVisible();
  for (const [index, id] of WORKSPACE_IDS.entries()) {
    await page.keyboard.press(String(index + 1));
    await expectActive(page, id);
  }

  expect(errors).toEqual([]);
});

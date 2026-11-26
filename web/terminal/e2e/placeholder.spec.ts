import { expect, test } from "@playwright/test";

// Placeholder E2E test ("заглушка") verifying the scaffold mounts in a real browser.
test("renders the placeholder terminal heading", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: /terminal/i })).toBeVisible();
});

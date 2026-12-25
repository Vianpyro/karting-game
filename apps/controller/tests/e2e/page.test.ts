import { expect, test } from "./station";

test("a page without a code asks for one", async ({ page, server }) => {
  await page.goto(server);
  await expect(page.getByRole("status")).toHaveText(/Scan the code/);
  await expect(page.getByRole("button", { name: "Play" })).toBeHidden();
});

test("the choices of the player are remembered", async ({ page, server }) => {
  // The form shows while the phone connects.
  await page.goto(`${server}/#${"0".repeat(32)}`);
  await page.evaluate(() => localStorage.setItem("settings", "tilt manual"));
  await page.reload();
  await expect(page.locator("[value=tilt]")).toBeChecked();
  await expect(page.locator("[value=manual]")).toBeChecked();
});

test.describe("a phone in French", () => {
  test.use({ locale: "fr-CA" });

  test("has the page in French", async ({ page, server }) => {
    await page.goto(`${server}/#${"0".repeat(32)}`);
    await expect(page.locator("html")).toHaveAttribute("lang", "fr");
    await expect(page.getByRole("status")).toHaveText(/plus valable/);
  });
});

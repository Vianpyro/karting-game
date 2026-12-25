import { expect, test } from "./station";

test("a page without a code asks for one", async ({ page, server }) => {
  await page.goto(server);
  await expect(page.getByRole("status")).toHaveText(/Scannez le code/);
  await expect(page.getByRole("button", { name: "Jouer" })).toBeHidden();
});

test("the choices of the player are remembered", async ({ page, server }) => {
  // The form shows while the phone connects.
  await page.goto(`${server}/#${"0".repeat(32)}`);
  await page.evaluate(() => localStorage.setItem("settings", "tilt manual"));
  await page.reload();
  await expect(page.locator("[value=tilt]")).toBeChecked();
  await expect(page.locator("[value=manual]")).toBeChecked();
});

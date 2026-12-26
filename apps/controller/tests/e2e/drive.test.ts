import type { Page } from "@playwright/test";
import { expect, test } from "./station";

async function join(page: Page, invitation: string): Promise<void> {
  await page.goto(invitation);
  await expect(page.getByRole("status").first()).toHaveText("Connected. You are player 1.");
}

test("a finger steers while another drifts", async ({ page, station }) => {
  await join(page, station.invitation);
  await page.getByRole("button", { name: "Play" }).click();
  await expect(page.locator("#number")).toHaveText("1");
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Accelerate Up");

  // The controls are turned by a quarter, so their right is the bottom of this page.
  const touch = async (type: string, id: number, x: number, y: number) =>
    page.locator("#drive").dispatchEvent(type, { pointerId: id, clientX: x, clientY: y });
  await touch("pointerdown", 1, 100, 200);
  await touch("pointermove", 1, 100, 400);
  await expect.poll(() => station.inputs.at(-1)).toBe("1.00 Accelerate Up");

  const drift = await page.getByText("Drift").boundingBox();
  if (!drift) throw new Error("the drift button shows");
  await touch("pointerdown", 2, drift.x + drift.width / 2, drift.y + drift.height / 2);
  await expect.poll(() => station.inputs.at(-1)).toBe("1.00 Accelerate Down");
  await touch("pointerup", 1, 100, 400);
  await touch("pointerup", 2, 0, 0);
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Accelerate Up");
});

test("the standings are asked for while a button is held", async ({ page, station }) => {
  await join(page, station.invitation);
  await page.getByText("By hand").click();
  await page.getByRole("button", { name: "Play" }).click();
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
  const ranks = await page.getByText("Ranks").boundingBox();
  if (!ranks) throw new Error("the button of the standings shows");
  const at = { clientX: ranks.x + ranks.width / 2, clientY: ranks.y + ranks.height / 2 };
  await page.locator("#drive").dispatchEvent("pointerdown", { pointerId: 1, ...at });
  await expect.poll(() => station.inputs.at(-1)).toBe("standings");
  await page.locator("#drive").dispatchEvent("pointerup", { pointerId: 1, ...at });
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
});

test("a kart whose player accelerates by hand waits for them", async ({ page, station }) => {
  await join(page, station.invitation);
  await page.getByText("By hand").click();
  await page.getByRole("button", { name: "Play" }).click();
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
});

test("a code of a closed game asks for the new one", async ({ page, station }) => {
  await join(page, station.invitation);
  station.stop();
  await page.reload();
  await expect(page.getByRole("status").first()).toHaveText(/no longer valid/);
});

test("a page that is closed frees its place at once", async ({ page, station }) => {
  await join(page, station.invitation);
  await expect.poll(() => station.inputs.length).toBeGreaterThan(0);
  await page.goto("about:blank");
  await expect.poll(() => station.inputs.at(-1), { timeout: 2_000 }).toBe("gone");
});

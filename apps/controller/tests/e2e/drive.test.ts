import type { Page } from "@playwright/test";
import { expect, test } from "./station";

async function join(page: Page, invitation: string): Promise<void> {
  await page.goto(invitation);
  await expect(page.getByRole("status").first()).toHaveText("Connected. You are player 1.");
}

async function startRace(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Play" }).click();
  await page.getByRole("button", { name: "Start" }).click();
  await expect(page.locator("#remote")).toBeHidden();
}

test("a finger steers while another drifts", async ({ page, station }) => {
  await join(page, station.invitation);
  await startRace(page);
  await expect(page.locator("#number")).toHaveText("1");
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Accelerate Up");

  // The controls are turned by a quarter, so their right is the bottom of this page.
  const touch = async (type: string, id: number, x: number, y: number) =>
    page.locator("#drive").dispatchEvent(type, { pointerId: id, clientX: x, clientY: y });
  await touch("pointerdown", 1, 100, 200);
  await touch("pointermove", 1, 100, 400);
  await expect.poll(() => station.inputs.at(-1)).toBe("1.00 Accelerate Up");

  const drift = await page.locator("[data-button=drift]").boundingBox();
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
  await startRace(page);
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
  const ranks = await page.getByText("Ranks").boundingBox();
  if (!ranks) throw new Error("the button of the standings shows");
  const at = { clientX: ranks.x + ranks.width / 2, clientY: ranks.y + ranks.height / 2 };
  await page.locator("#drive").dispatchEvent("pointerdown", { pointerId: 1, ...at });
  await expect.poll(() => station.inputs.at(-1)).toBe("standings");
  await page.locator("#drive").dispatchEvent("pointerup", { pointerId: 1, ...at });
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
});

test("the standings replace the controls after the finish", async ({ page, station }) => {
  await page.setViewportSize({ width: 340, height: 667 });
  await join(page, station.invitation);
  await startRace(page);
  await expect(page.locator("#rank")).toHaveText("2nd");
  await expect(page.locator("#standings")).toBeHidden();
  const brake = await page.getByText("Brake").boundingBox();
  if (!brake) throw new Error("the brake shows");
  const at = { clientX: brake.x + brake.width / 2, clientY: brake.y + brake.height / 2 };
  await page.locator("#drive").dispatchEvent("pointerdown", { pointerId: 1, ...at });
  await expect(page.getByRole("listitem")).toHaveText(["1st21:20.01", "2nd11:23.45"]);
  await expect(page.getByText("Brake")).toBeHidden();
  await expect(page.locator("#rank")).toHaveText("");
  await expect.poll(() => station.inputs.at(-1), "nothing stays held").toBe("0.00 Accelerate Up");

  const button = page.locator('[data-button="drift"]');
  await expect(button).toHaveText("Ready?");
  const ready = await button.boundingBox();
  if (!ready) throw new Error("the player can say that they are ready");
  const there = { clientX: ready.x + ready.width / 2, clientY: ready.y + ready.height / 2 };
  await page.locator("#drive").dispatchEvent("pointerdown", { pointerId: 2, ...there });
  await expect(button).toHaveText("Ready!");
});

test("the menu is reached from the phone until a race starts", async ({ page, station }) => {
  await page.setViewportSize({ width: 340, height: 667 });
  await join(page, station.invitation);
  await page.getByRole("button", { name: "Play" }).click();
  await expect(page.getByText("Brake")).toBeHidden();
  const asked = ["Up", "Left", "Right", "Down", "OK", "Back", "Next page"];
  for (const name of asked) await page.getByRole("button", { name, exact: true }).click();
  const told = ["Up", "Left", "Right", "Down", "Press", "Back", "Page"];
  await expect.poll(() => station.inputs.filter((line) => told.includes(line))).toEqual(told);

  await page.getByRole("button", { name: "Ready?" }).click();
  await page.getByRole("button", { name: "Ready!" }).click();
  await expect(page.getByRole("button", { name: "Ready?" })).toBeVisible();

  await page.getByRole("button", { name: "Start" }).click();
  await expect.poll(() => station.inputs).toContain("Start");
  await expect(page.getByRole("button", { name: "OK" })).toBeHidden();
  await expect(page.getByText("Brake")).toBeVisible();
});

test("an arrow that stays down moves until it is let go", async ({ page, station }) => {
  await join(page, station.invitation);
  await page.getByRole("button", { name: "Play" }).click();
  const downs = () => station.inputs.filter((line) => line === "Down").length;
  const down = page.getByRole("button", { name: "Down" });
  await down.dispatchEvent("pointerdown");
  await expect.poll(downs).toBeGreaterThan(3);
  await down.dispatchEvent("pointerup");
  await page.waitForTimeout(300);
  const count = downs();
  await page.waitForTimeout(500);
  expect(downs()).toBe(count);
});

test("a kart whose player accelerates by hand waits for them", async ({ page, station }) => {
  await join(page, station.invitation);
  await page.getByText("By hand").click();
  await startRace(page);
  await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Coast Up");
});

test.describe("a phone that cannot reach the screen", () => {
  test.use({ road: "relayed" });

  test("drives through the server", async ({ page, station }) => {
    await join(page, station.invitation);
    await startRace(page);
    await expect.poll(() => station.inputs.at(-1)).toBe("0.00 Accelerate Up");
  });

  test("can use the address that the server gives of itself", async ({ page, station }) => {
    await page.addInitScript(() => {
      const describe: (
        this: RTCPeerConnection,
        answer: RTCSessionDescriptionInit,
      ) => Promise<void> = RTCPeerConnection.prototype.setRemoteDescription;
      RTCPeerConnection.prototype.setRemoteDescription = function (
        answer: RTCSessionDescriptionInit,
      ) {
        const sdp = answer.sdp?.replace(/^a=candidate.*\r\n/gm, "") ?? "";
        return describe.call(this, { type: answer.type, sdp });
      };
    });
    await join(page, station.invitation);
  });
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

test("a seat given while the phone still connects is not lost", async ({ page, station }) => {
  await page.addInitScript({
    content: `
      const add = RTCPeerConnection.prototype.addIceCandidate;
      RTCPeerConnection.prototype.addIceCandidate = async function (candidate) {
        await add.call(this, candidate);
        await new Promise((done) => setTimeout(done, 1000));
      };`,
  });
  await join(page, station.invitation);
});

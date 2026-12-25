import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { label, languageOf, textsIn } from "../src/texts";

test("the phone's first known language is used, and English otherwise", () => {
  expect(languageOf(["fr-CA", "en"])).toBe("fr");
  expect(languageOf(["de-DE", "FR", "en"])).toBe("fr");
  expect(languageOf(["en-GB", "fr"])).toBe("en");
  expect(languageOf(["frr", "constructor"])).toBe("en");
  expect(languageOf([])).toBe("en");
});

test("the page is written with the English texts", () => {
  const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const labels = [...page.matchAll(/data-text="([^"]*)">([^<]*)</g)];
  expect(labels.length).toBe(page.split("data-text=").length - 1);
  for (const [, name = "", text] of labels) expect(text).toBe(label(textsIn("en"), name));
  expect(() => label(textsIn("en"), "playing")).toThrow();
});

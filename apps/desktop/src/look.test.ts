import { expect, test } from "vitest";
import { gridSettings } from "./look";

test("GridCraft gets the app's look and keeps its other settings", () => {
  expect(JSON.parse(gridSettings('{"dark":false,"systemTheme":true,"language":"de"}', true))).toEqual(
    { dark: true, systemTheme: false, language: "de" },
  );
  for (const junk of [null, "", "not json", "[1]", "null", "3"])
    expect(JSON.parse(gridSettings(junk, false))).toEqual({ dark: false, systemTheme: false });
});

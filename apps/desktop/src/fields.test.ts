import { expect, it } from "vitest";
import { fieldNames, fillPreview, skillFiles } from "./fields";

it("previews unique fields with literal substitutions, leaving missing fields visible", () => {
  const text = "{{party}} owes {{rent}} to {{party}}";
  expect(fieldNames(text)).toEqual(["party", "rent"]);
  expect(fillPreview(text, { party: "$& {{rent}}" })).toBe(
    "$& {{rent}} owes {{rent}} to $& {{rent}}",
  );
});
it("rejects unrelated files before reading a skill", async () => {
  await expect(
    skillFiles(
      ["skill.toml", "prompt.md", "script.py"].map(
        (name) => new File([""], name),
      ),
    ),
  ).rejects.toThrow("Select");
});

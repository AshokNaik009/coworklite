import { expect, test } from "vitest";
import { decode, editorFor, encode } from "./office";

test("file bytes survive the trip to the editor and back", () => {
  const bytes = Uint8Array.from({ length: 100_001 }, (_, i) => (i * 7) % 256);
  expect(decode(encode(bytes))).toEqual(bytes);
  expect(encode(new Uint8Array())).toBe("");
});

test("only Office files reach an editor", () => {
  expect(editorFor("Lease.DOCX")?.id).toBe("wordcraft");
  expect(editorFor("Rent.xlsx")?.id).toBe("gridcraft");
  expect(editorFor("Lease.pdf")).toBeUndefined();
  expect(editorFor("constructor")).toBeUndefined();
});

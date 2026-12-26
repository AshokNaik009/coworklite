import { afterEach, expect, it, vi } from "vitest";
import { editorCode } from "./code";

afterEach(() => vi.unstubAllGlobals());

it("loads an editor once, and again after a failure", async () => {
  const module = {} as WebAssembly.Module;
  const compile = vi
    .spyOn(WebAssembly, "compileStreaming")
    .mockRejectedValueOnce(new Error("no file"))
    .mockResolvedValue(module);
  vi.stubGlobal("fetch", vi.fn());
  await expect(editorCode("/a.wasm")).rejects.toThrow("no file");
  expect(await editorCode("/a.wasm")).toBe(module);
  expect(await editorCode("/a.wasm")).toBe(module);
  expect(compile).toHaveBeenCalledTimes(2);
  await editorCode("/b.wasm");
  expect(compile).toHaveBeenCalledTimes(3);
});

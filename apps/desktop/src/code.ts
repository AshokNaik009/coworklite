/** The editors' compiled code, 42 to 122 MB each. Loading it for every document
    kept the app unpacking the same file, and documents opened quickly one after
    another waited for each other. It is loaded once and shared instead. */
const loaded = new Map<string, Promise<WebAssembly.Module>>();

export function editorCode(url: string) {
  let code = loaded.get(url);
  if (!code) {
    code = WebAssembly.compileStreaming(fetch(url));
    loaded.set(url, code);
    // "Try again" must be able to load it afresh.
    code.catch(() => loaded.delete(url));
  }
  return code;
}

declare global {
  interface Window {
    /** Called by the editor pages. See tools/editor-page.pl. */
    editorCode?: typeof editorCode;
  }
}

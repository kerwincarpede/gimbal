import { readFileSync } from "node:fs";

/**
 * Applies real stylesheets to the test document, which Vitest leaves out, so
 * a test can check a computed style. Paths are relative to src/nimble.
 * Returns a function that removes them again.
 */
export function applyCss(...files: string[]): () => void {
  const style = document.createElement("style");
  style.textContent = files.map((file) => readFileSync(file, "utf8")).join("\n");
  document.head.append(style);
  return () => style.remove();
}

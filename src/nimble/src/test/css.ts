import { readFileSync } from "node:fs";

export function applyCss(...files: string[]): () => void {
  const style = document.createElement("style");
  style.textContent = files.map((file) => readFileSync(file, "utf8")).join("\n");
  document.head.append(style);
  return () => style.remove();
}

import type { Diagnostic } from "@codemirror/lint";
import type { Text } from "@codemirror/state";
import type { TextError } from "./types";

/** Where a 1-based line and column from Rust falls in `doc`. */
export function position(doc: Text, line: number, column: number): number {
  const at = doc.line(Math.min(Math.max(line, 1), doc.lines));
  return Math.min(at.from + Math.max(column, 1) - 1, at.to);
}

/** Rust's problems as CodeMirror diagnostics, each marking the rest of its line. */
export function diagnostics(doc: Text, errors: TextError[]): Diagnostic[] {
  return errors.map((error) => {
    const from = position(doc, error.line, error.column);
    return { from, to: Math.max(from, doc.lineAt(from).to), severity: "error", message: error.message };
  });
}

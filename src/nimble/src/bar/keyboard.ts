export function moveFocus(index: number, count: number, key: string, shift = false): number | null {
  if (count <= 0) return null;
  const forward = key === "ArrowRight" || key === "ArrowDown" || (key === "Tab" && !shift);
  const backward = key === "ArrowLeft" || key === "ArrowUp" || (key === "Tab" && shift);
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  if (forward) return index < 0 ? 0 : (index + 1) % count;
  if (backward) return index < 0 ? count - 1 : (index - 1 + count) % count;
  return null;
}

export function stepsOut(index: number, count: number, key: string, shift = false): "first" | "last" | null {
  const forward = key === "ArrowRight" || key === "ArrowDown" || (key === "Tab" && !shift);
  const backward = key === "ArrowLeft" || key === "ArrowUp" || (key === "Tab" && shift);
  if (!forward && !backward) return null;
  if (count <= 0) return forward ? "first" : "last";
  if (forward && index === count - 1) return "first";
  if (backward && index === 0) return "last";
  return null;
}

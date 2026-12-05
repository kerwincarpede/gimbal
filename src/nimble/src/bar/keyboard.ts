/**
 * Where keyboard focus goes from the slot at `index` among `count` slots, or
 * null when the key does nothing. Focus wraps at both ends.
 */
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

/**
 * Whether a key steps out past the end of the stops: forwards from the last
 * stop or backwards from the first. Home, End and a key with nothing focused
 * stay inside. With no stops, any step leaves.
 */
export function stepsOut(index: number, count: number, key: string, shift = false): "first" | "last" | null {
  const forward = key === "ArrowRight" || key === "ArrowDown" || (key === "Tab" && !shift);
  const backward = key === "ArrowLeft" || key === "ArrowUp" || (key === "Tab" && shift);
  if (!forward && !backward) return null;
  if (count <= 0) return forward ? "first" : "last";
  if (forward && index === count - 1) return "first";
  if (backward && index === 0) return "last";
  return null;
}

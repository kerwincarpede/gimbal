import { forget, remember, remembered } from "../leader/storage";

export type BehaviourPage = "keys" | "layout" | "rules" | "events";
export type BarPart = "numbers" | "frontApp" | "aiUsage" | "cpu" | "memory" | "battery" | "volume" | "clock";

export type Selection =
  | { kind: "desktop" }
  | { kind: "workspace"; workspace: string; index: number }
  | { kind: "display"; display: string }
  | { kind: "bar"; display: string | null }
  | { kind: "barPart"; part: BarPart; display: string | null }
  | { kind: "focus" }
  | { kind: "layout"; display: string | null }
  | { kind: "setup"; page: BehaviourPage }
  | { kind: "guide" };

const KEY = "nimble.workspaces.selection";

export const BAR_PART_NAMES: Record<BarPart, string> = {
  numbers: "Workspace numbers", frontApp: "Front app", aiUsage: "AI usage", cpu: "CPU", memory: "Memory",
  battery: "Battery", volume: "Volume", clock: "Clock",
};

/** The one line of guidance that opens each pane. */
export function guidance(selection: Selection): string {
  switch (selection.kind) {
    case "desktop": return "Select a display, the bar, a window or a Workspace to change it.";
    case "workspace": return "A Workspace groups windows on one display. Switch to it with its keys or the bar.";
    case "display": return "This display's Workspaces, layout and bar. Nimble keeps its settings while it's unplugged.";
    case "bar": return "The Workspace bar shows your Workspaces and readings at the top of each display.";
    case "barPart": return selection.part === "numbers"
      ? "Each number is a Workspace on this display. On the real bar, click a number to switch to it."
      : `${BAR_PART_NAMES[selection.part]} is a reading on the bar. Show it or hide it on this display.`;
    case "focus": return "The focus highlight marks the window that has the keyboard.";
    case "layout": return "How windows share this display, and the space between them.";
    case "setup": return selection.page === "keys" ? "Keys switch to a Workspace, or send the front window to one."
      : selection.page === "layout" ? "The layout and gaps every display uses unless it has its own."
        : selection.page === "rules" ? "App rules keep some windows floating or out of Workspaces."
          : "Events run a command when the Workspace or the focused window changes.";
    case "guide": return "Five steps to your first Workspace. Each one changes the picture.";
  }
}

const KINDS = new Set(["desktop", "workspace", "display", "bar", "barPart", "focus", "layout", "setup", "guide"]);

export function rememberedSelection(): Selection | null {
  try {
    const value = JSON.parse(remembered(KEY) ?? "null") as Selection | null;
    return value && typeof value === "object" && KINDS.has(value.kind) ? value : null;
  } catch {
    return null;
  }
}

export function rememberSelection(selection: Selection | null) {
  if (selection) remember(KEY, JSON.stringify(selection));
  else forget(KEY);
}

/**
 * Workspace keys in `[shortcuts.direct]` of tiling.toml: which chord does
 * what, clashes, reserved chords and the suggested set. Only the bindings a
 * change is about are touched; every other key keeps its spelling and line.
 */
import type { Platform } from "../runtime/types";
import type { ShortcutValue, TilingSettings } from "./tiling";

/** A row and column of the Keys screen. */
export type KeyCell =
  | { kind: "switch" | "send"; workspace: string }
  | { kind: "previous" | "next" | "back" }
  | { kind: "window"; command: WindowCommand };

/**
 * The window commands the Keys screen binds, spelled as `Action::parse` in
 * src-tauri/src/tiling/actions.rs reads them.
 */
export const WINDOW_COMMANDS = [
  "focus left", "focus down", "focus up", "focus right",
  "move left", "move down", "move up", "move right",
  "join left", "join down", "join up", "join right",
  "previous", "next", "resize shrink", "resize grow", "balance",
  "toggle-layout", "toggle-float", "toggle-fullscreen", "flatten", "close-others", "bar-focus",
  "toggle-display-awake", "toggle-nimble",
] as const;
export type WindowCommand = typeof WINDOW_COMMANDS[number];

/** A Workspace command, read as `DeskCommand::parse` in src-tauri/src/tiling/actions.rs reads it. */
export interface DeskBinding {
  prefix: "workspace-" | "desk-";
  verb: "switch" | "next" | "previous" | "back" | "send" | "send-and-follow" | "move-all-then-switch";
  workspace?: string;
  noWrap: boolean;
}

const NAMED = new Set(["switch", "send", "send-and-follow", "move-all-then-switch"]);
const STEPS = new Set(["next", "previous"]);

export function parseDesk(text: string): DeskBinding | null {
  const trimmed = text.trim();
  const space = trimmed.search(/\s/);
  const word = space < 0 ? trimmed : trimmed.slice(0, space);
  const rest = space < 0 ? "" : trimmed.slice(space).trim();
  const match = /^(workspace-|desk-)(.+)$/.exec(word);
  if (!match) return null;
  const verb = match[2] as DeskBinding["verb"];
  const prefix = match[1] as DeskBinding["prefix"];
  if (NAMED.has(verb)) return rest ? { prefix, verb, workspace: rest, noWrap: false } : null;
  if (STEPS.has(verb)) {
    if (!rest) return { prefix, verb, noWrap: false };
    return rest === "--no-wrap" ? { prefix, verb, noWrap: true } : null;
  }
  return verb === "back" && !rest ? { prefix, verb, noWrap: false } : null;
}

const MODIFIER_ALIASES: Record<string, string> = {
  control: "control", ctrl: "control", alt: "alt", option: "alt", shift: "shift",
  super: "super", meta: "super", cmd: "super", command: "super", cmdorctrl: "super", commandorcontrol: "super",
};
/** The order Nimble writes a chord's modifiers in, everywhere it shows one. */
export const MODIFIER_ORDER = ["control", "alt", "shift", "super"];
const SHORT_KEYS: Record<string, string> = { comma: ",", period: ".", slash: "/", semicolon: ";", quote: "'", minus: "-", equal: "=", bracketleft: "[", bracketright: "]", backquote: "`" };

/** The main key of a chord, the same however it is spelled: `KeyJ` and `j` are `j`. */
function mainKey(key: string): string {
  const lower = key.toLowerCase();
  const letter = /^key([a-z])$/.exec(lower);
  if (letter) return letter[1];
  const digit = /^digit([0-9])$/.exec(lower);
  if (digit) return digit[1];
  return SHORT_KEYS[lower] ?? lower;
}

/**
 * One identity for every spelling of a chord, so `Option+KeyJ` and `Alt+J`
 * clash as they do when Nimble registers them.
 */
export function chordId(chord: string): string {
  const parts = chord.split("+").map((part) => part.trim()).filter(Boolean);
  const main = parts.pop() ?? "";
  const mods = new Set<string>();
  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "hyper") MODIFIER_ORDER.forEach((mod) => mods.add(mod));
    else mods.add(MODIFIER_ALIASES[lower] ?? lower);
  }
  return [...MODIFIER_ORDER.filter((mod) => mods.has(mod)), ...[...mods].filter((mod) => !MODIFIER_ORDER.includes(mod)).sort(), mainKey(main)].join("+");
}

/** A recorded chord (`Alt+Digit1`) as tiling.toml usually spells it (`Alt+1`). */
export function shortChord(recorded: string): string {
  const parts = recorded.split("+");
  const main = parts.pop() ?? "";
  const short = /^Key([A-Z])$/.exec(main)?.[1] ?? /^Digit([0-9])$/.exec(main)?.[1] ?? main;
  return [...parts, short].join("+");
}

function hasModifier(chord: string): boolean {
  return chordId(chord).includes("+");
}

/** Chords the system keeps for itself on each platform. */
const RESERVED: Record<Platform, Record<string, string>> = {
  macos: {
    "super+tab": "⌘ Tab", "shift+super+tab": "⌘ ⇧ Tab", "super+space": "⌘ Space", "control+space": "⌃ Space",
    "super+q": "⌘ Q", "super+h": "⌘ H", "super+m": "⌘ M", "super+w": "⌘ W", "alt+super+escape": "⌥ ⌘ Esc",
    "control+super+q": "⌃ ⌘ Q", "shift+super+3": "⌘ ⇧ 3", "shift+super+4": "⌘ ⇧ 4", "shift+super+5": "⌘ ⇧ 5",
  },
  windows: {
    "alt+tab": "Alt+Tab", "shift+alt+tab": "Alt+Shift+Tab", "alt+f4": "Alt+F4", "control+alt+delete": "Ctrl+Alt+Delete",
    "super+l": "Win+L", "super+d": "Win+D", "super+tab": "Win+Tab", "control+shift+escape": "Ctrl+Shift+Esc",
  },
  linux: {
    "alt+tab": "Alt+Tab", "shift+alt+tab": "Alt+Shift+Tab", "alt+f4": "Alt+F4", "control+alt+delete": "Ctrl+Alt+Delete",
    "super+l": "Super+L", "control+alt+t": "Ctrl+Alt+T",
  },
};

/** Why the system keeps `chord`, or null. */
export function reservedBy(chord: string, platform: Platform): string | null {
  const id = chordId(chord);
  if (!(id in RESERVED[platform])) return null;
  return { macos: "macOS", windows: "Windows", linux: "Your desktop" }[platform] + ` keeps ${RESERVED[platform][id]}. Pick another.`;
}

function directKeys(settings: TilingSettings | null): Record<string, ShortcutValue> {
  return settings?.shortcuts?.direct ?? {};
}

function fits(cell: Exclude<KeyCell, { kind: "window" }>, binding: DeskBinding): boolean {
  switch (cell.kind) {
    case "switch":
      return binding.verb === "switch" && binding.workspace === cell.workspace;
    case "send":
      return binding.verb === "send-and-follow" && binding.workspace === cell.workspace;
    default:
      return binding.verb === cell.kind;
  }
}

/** Whether a key's value is what `cell` does. */
function holds(cell: KeyCell, value: ShortcutValue): boolean {
  if (typeof value !== "string") return false;
  if (cell.kind === "window") return value.trim().replace(/\s+/g, " ") === cell.command;
  const binding = parseDesk(value);
  return !!binding && fits(cell, binding);
}

/** The chords bound to a cell, as the file spells them. */
export function chordsFor(settings: TilingSettings | null, cell: KeyCell): string[] {
  return Object.entries(directKeys(settings))
    .filter(([, value]) => holds(cell, value))
    .map(([chord]) => chord);
}

/** The prefix new Workspace commands use: the one the file already uses, else `workspace-`. */
export function commandPrefix(settings: TilingSettings | null): DeskBinding["prefix"] {
  const bindings = [...Object.values(directKeys(settings)), ...Object.values(settings?.shortcuts?.service ?? {})]
    .filter((value): value is string => typeof value === "string")
    .map(parseDesk);
  const legacy = bindings.some((binding) => binding?.prefix === "desk-");
  const current = bindings.some((binding) => binding?.prefix === "workspace-");
  return legacy && !current ? "desk-" : "workspace-";
}

/** Whether previous and next stop at the ends: `stop`, `wrap`, `mixed`, or null with no step keys. */
export function wrapState(settings: TilingSettings | null): "stop" | "wrap" | "mixed" | null {
  const steps = Object.values(directKeys(settings))
    .map((value) => (typeof value === "string" ? parseDesk(value) : null))
    .filter((binding): binding is DeskBinding => !!binding && STEPS.has(binding.verb));
  if (!steps.length) return null;
  if (steps.every((binding) => binding.noWrap)) return "stop";
  return steps.some((binding) => binding.noWrap) ? "mixed" : "wrap";
}

function command(cell: KeyCell, prefix: DeskBinding["prefix"], stop: boolean): string {
  switch (cell.kind) {
    case "window":
      return cell.command;
    case "switch":
      return `${prefix}switch ${cell.workspace}`;
    case "send":
      return `${prefix}send-and-follow ${cell.workspace}`;
    case "back":
      return `${prefix}back`;
    default:
      return `${prefix}${cell.kind}${stop ? " --no-wrap" : ""}`;
  }
}

const WINDOW_WORDS: Record<string, string> = {
  next: "focuses the next window", previous: "focuses the previous window", "resize grow": "makes the window bigger",
  "resize shrink": "makes the window smaller", balance: "evens out window sizes", flatten: "flattens the layout",
  "toggle-layout": "switches between Tiles and Accordion", "toggle-float": "floats or tiles the window",
  "toggle-fullscreen": "makes the window fill the display", "close-others": "closes the other windows",
  reload: "reloads tiling.toml", service: "starts service mode", "bar-focus": "moves the keyboard to the Workspace bar",
  "toggle-display-awake": "keeps the display awake or lets it sleep", "toggle-nimble": "shows or hides Nimble",
};
const DIRECTION_WORDS: Record<string, string> = { left: "to the left", right: "to the right", up: "above", down: "below" };

/** What a binding does, as the end of a sentence: "focuses the window to the left". */
export function describe(value: ShortcutValue): string {
  if (typeof value !== "string") return "runs a command";
  const desk = parseDesk(value);
  if (desk) {
    switch (desk.verb) {
      case "switch": return `switches to ${desk.workspace}`;
      case "send": return `sends the window to ${desk.workspace}`;
      case "send-and-follow": return `sends the window to ${desk.workspace} and follows`;
      case "move-all-then-switch": return `moves every window to ${desk.workspace}`;
      case "next": return "goes to the next Workspace";
      case "previous": return "goes to the previous Workspace";
      case "back": return "goes back to the last Workspace";
    }
  }
  if (WINDOW_WORDS[value]) return WINDOW_WORDS[value];
  const [verb, direction] = value.split(" ");
  const where = DIRECTION_WORDS[direction];
  if (where && verb === "focus") return `focuses the window ${where}`;
  if (where && verb === "move") return `moves the window ${where}`;
  if (where && verb === "join") return `joins the window ${where}`;
  return `runs ${value}`;
}

/**
 * The key that shows or hides Nimble while tiling.toml binds no key to
 * `toggle-nimble`, as `DEFAULT_TOGGLE_NIMBLE` in
 * src-tauri/src/manager/shortcuts.rs sets it: ⌥ ` on macOS only.
 */
export const DEFAULT_TOGGLE_NIMBLE = "Alt+Backquote";

/** Whether the built-in `toggle-nimble` key is in use on `platform`. */
export function defaultToggleActive(settings: TilingSettings | null, platform: Platform): boolean {
  if (platform !== "macos") return false;
  const named = (value: ShortcutValue) => typeof value === "string" && value.trim() === "toggle-nimble";
  const id = chordId(DEFAULT_TOGGLE_NIMBLE);
  return !Object.values(directKeys(settings)).some(named)
    && !Object.values(settings?.shortcuts?.service ?? {}).some(named)
    && !Object.keys(directKeys(settings)).some((chord) => chordId(chord) === id);
}

/** What recording a chord into a cell would do. */
export type Assessment =
  | { kind: "ok" }
  | { kind: "same" }
  | { kind: "refused"; message: string }
  | { kind: "clash"; chord: string; does: string };

export function assess(
  settings: TilingSettings | null,
  cell: KeyCell,
  chord: string,
  leaderKeys: { name: string; key: string }[],
  platform: Platform,
): Assessment {
  if (!hasModifier(chord)) return { kind: "refused", message: "Keys need a modifier, such as ⌥ or Ctrl." };
  const reserved = reservedBy(chord, platform);
  if (reserved) return { kind: "refused", message: reserved };
  const id = chordId(chord);
  const leader = leaderKeys.find((leader) => chordId(leader.key) === id);
  if (leader) return { kind: "refused", message: `The ${leader.name} Leader Cut opens with this key. Pick another.` };
  const held = Object.entries(directKeys(settings)).find(([existing]) => chordId(existing) === id);
  if (!held) {
    const toggle = cell.kind === "window" && cell.command === "toggle-nimble";
    if (!toggle && id === chordId(DEFAULT_TOGGLE_NIMBLE) && defaultToggleActive(settings, platform)) {
      return { kind: "clash", chord: DEFAULT_TOGGLE_NIMBLE, does: describe("toggle-nimble") };
    }
    return { kind: "ok" };
  }
  if (holds(cell, held[1])) return { kind: "same" };
  return { kind: "clash", chord: held[0], does: describe(held[1]) };
}

function withDirect(settings: TilingSettings | null, direct: Record<string, ShortcutValue>): TilingSettings {
  const base = settings ?? {};
  return { ...base, shortcuts: { ...base.shortcuts, direct } };
}

/**
 * Binds `chord` to a cell, replacing the cell's own chords. A chord another
 * key already uses keeps its spelling and moves here, leaving that action
 * unbound; only do that once the person chose to.
 */
export function bind(settings: TilingSettings | null, cell: KeyCell, chord: string, stop = true): TilingSettings {
  const prefix = commandPrefix(settings);
  const own = new Set(chordsFor(settings, cell));
  const id = chordId(chord);
  const direct: Record<string, ShortcutValue> = {};
  let placed = false;
  for (const [existing, value] of Object.entries(directKeys(settings))) {
    if (chordId(existing) === id) {
      if (!placed) direct[existing] = command(cell, prefix, keepStop(value, stop));
      placed = true;
    } else if (!own.has(existing)) {
      direct[existing] = value;
    }
  }
  if (!placed) direct[chord] = command(cell, prefix, stop);
  return withDirect(settings, direct);
}

function keepStop(value: ShortcutValue, stop: boolean): boolean {
  const binding = typeof value === "string" ? parseDesk(value) : null;
  return binding && STEPS.has(binding.verb) ? binding.noWrap : stop;
}

/** Removes a cell's chords. */
export function unbind(settings: TilingSettings | null, cell: KeyCell): TilingSettings {
  const own = new Set(chordsFor(settings, cell));
  return withDirect(settings, Object.fromEntries(Object.entries(directKeys(settings)).filter(([chord]) => !own.has(chord))));
}

/** Sets whether direct previous and next stop at the ends, keeping each command's spelling. */
export function setWrap(settings: TilingSettings | null, stop: boolean): TilingSettings {
  return withDirect(settings, Object.fromEntries(Object.entries(directKeys(settings)).map(([chord, value]) => {
    const binding = typeof value === "string" ? parseDesk(value) : null;
    if (!binding || !STEPS.has(binding.verb)) return [chord, value];
    return [chord, `${binding.prefix}${binding.verb}${stop ? " --no-wrap" : ""}`];
  })));
}

/** Every Workspace cell of the Keys screen for these Workspaces, in reading order. */
export function cells(workspaces: string[]): KeyCell[] {
  return [
    ...workspaces.flatMap((workspace): KeyCell[] => [{ kind: "switch", workspace }, { kind: "send", workspace }]),
    { kind: "previous" }, { kind: "next" }, { kind: "back" },
  ];
}

/** Every window cell of the Keys screen, in reading order. */
export function windowCells(): KeyCell[] {
  return WINDOW_COMMANDS.map((command) => ({ kind: "window", command }));
}

/** Removes every Workspace chord the Keys screen shows; window keys stay. */
export function clearAll(settings: TilingSettings | null, workspaces: string[]): TilingSettings {
  return cells(workspaces).reduce<TilingSettings | null>((next, cell) => unbind(next, cell), settings) ?? {};
}

export interface Planned {
  cell: KeyCell;
  chord: string;
  /** Why the chord was left out, when it was. */
  skipped?: string;
}

/**
 * The suggested window keys, after AeroSpace's defaults: ⌥ H J K L to focus,
 * with ⇧ to move, ⌥ [ ] to step through windows, ⌥ - = to resize and a few
 * layout keys.
 */
const WINDOW_SUGGESTIONS: [WindowCommand, string][] = [
  ["focus left", "Alt+H"], ["focus down", "Alt+J"], ["focus up", "Alt+K"], ["focus right", "Alt+L"],
  ["move left", "Alt+Shift+H"], ["move down", "Alt+Shift+J"], ["move up", "Alt+Shift+K"], ["move right", "Alt+Shift+L"],
  ["previous", "Alt+BracketLeft"], ["next", "Alt+BracketRight"],
  ["resize shrink", "Alt+Minus"], ["resize grow", "Alt+Equal"], ["balance", "Alt+Shift+Equal"],
  ["toggle-layout", "Alt+Slash"], ["toggle-float", "Alt+Shift+Space"], ["toggle-fullscreen", "Alt+Shift+F"],
  ["bar-focus", "Alt+B"], ["toggle-display-awake", "Alt+C"],
];

/**
 * The suggested keys for empty cells. Workspaces get ⌥ and ⌥ ⇧ with each of
 * the first nine Workspaces' numbers, and ⌥ , ⌥ . ⌥ Tab to step and go
 * back; `window` gets the window keys instead. A suggestion that is already
 * taken, reserved or a Leader Cut's is skipped with its reason; nothing is
 * replaced.
 */
export function suggestions(
  settings: TilingSettings | null,
  workspaces: string[],
  leaderKeys: { name: string; key: string }[],
  platform: Platform,
  group: "workspace" | "window" = "workspace",
): Planned[] {
  const wanted: [KeyCell, string][] = group === "window"
    ? WINDOW_SUGGESTIONS.map(([command, chord]) => [{ kind: "window", command }, chord])
    : [
      ...workspaces.slice(0, 9).flatMap((workspace, index): [KeyCell, string][] => [
        [{ kind: "switch", workspace }, `Alt+${index + 1}`],
        [{ kind: "send", workspace }, `Alt+Shift+${index + 1}`],
      ]),
      [{ kind: "previous" }, "Alt+Comma"],
      [{ kind: "next" }, "Alt+Period"],
      [{ kind: "back" }, "Alt+Tab"],
    ];
  return wanted
    .filter(([cell]) => !chordsFor(settings, cell).length)
    .map(([cell, chord]) => {
      const verdict = assess(settings, cell, chord, leaderKeys, platform);
      if (verdict.kind === "refused") return { cell, chord, skipped: verdict.message };
      if (verdict.kind === "clash") return { cell, chord, skipped: `Already ${verdict.does}.` };
      return { cell, chord };
    });
}

/** Binds every planned chord that wasn't skipped. */
export function applyPlan(settings: TilingSettings | null, plan: Planned[], stop: boolean): TilingSettings {
  return plan.filter((step) => !step.skipped).reduce<TilingSettings | null>((next, step) => bind(next, step.cell, step.chord, stop), settings) ?? {};
}

/**
 * Renumbers digit keys so each of the first nine Workspaces' switch and
 * send keys use its position, keeping their modifiers. A digit key held by
 * something else stays where it was and is listed.
 */
export function renumber(settings: TilingSettings | null, workspaces: string[]): { settings: TilingSettings; skipped: Planned[] } {
  const prefix = commandPrefix(settings);
  const moves: { from: string; to: string; value: string; cell: KeyCell }[] = [];
  workspaces.slice(0, 9).forEach((workspace, index) => {
    for (const kind of ["switch", "send"] as const) {
      const cell: KeyCell = { kind, workspace };
      for (const chord of chordsFor(settings, cell)) {
        const parts = chord.split("+");
        const main = parts.pop() ?? "";
        const digit = /^(?:Digit)?([1-9])$/i.exec(main);
        if (!digit || Number(digit[1]) === index + 1) continue;
        const to = [...parts, /^Digit/i.test(main) ? `Digit${index + 1}` : `${index + 1}`].join("+");
        moves.push({ from: chord, to, value: command(cell, prefix, true), cell });
      }
    }
  });
  const moving = new Set(moves.map((move) => move.from));
  const direct: Record<string, ShortcutValue> = Object.fromEntries(Object.entries(directKeys(settings)).filter(([chord]) => !moving.has(chord)));
  const held = (chord: string) => Object.keys(direct).find((existing) => chordId(existing) === chordId(chord));
  const skipped: Planned[] = [];
  const kept: typeof moves = [];
  for (const move of moves) {
    const taken = held(move.to);
    if (taken) {
      kept.push(move);
      skipped.push({ cell: move.cell, chord: move.to, skipped: `Already ${describe(direct[taken])}.` });
    } else {
      direct[move.to] = move.value;
    }
  }
  // A key that couldn't move keeps its old chord, unless another move took it.
  for (const move of kept) {
    if (!held(move.from)) direct[move.from] = directKeys(settings)[move.from];
    else skipped.push({ cell: move.cell, chord: move.from, skipped: "Removed, because another Workspace now uses it." });
  }
  return { settings: withDirect(settings, direct), skipped };
}

/** Whether any of the first nine Workspaces has a digit key that doesn't match its position. */
export function digitsOutOfOrder(settings: TilingSettings | null, workspaces: string[]): boolean {
  return workspaces.slice(0, 9).some((workspace, index) => (["switch", "send"] as const).some((kind) =>
    chordsFor(settings, { kind, workspace }).some((chord) => {
      const digit = /(?:^|\+)(?:Digit)?([1-9])$/i.exec(chord);
      return !!digit && Number(digit[1]) !== index + 1;
    })));
}

/**
 * The chords the system refused to register, from the manager's shortcut
 * error (`Cannot register alt+Digit7, alt+Digit8: …`), as chord identities.
 * The manager skips only these; every other key still works.
 */
export function refusedChords(error: string | null | undefined): string[] {
  const match = /^Cannot register (\S+(?:, \S+)*):/.exec(error ?? "");
  return match ? match[1].split(", ").map(chordId) : [];
}

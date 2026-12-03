import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { HostContext } from "../app/platform";
import type { Platform } from "../runtime/types";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { AppRule, AppRulesSnapshot, InstalledApp, PendingExclusionRelease, RuleChange } from "../workspace/api";
import { forgetInstalledApps } from "../workspace/apps";
import { sameRule } from "./ruleModel";
import type { Management, ManagementStatus, WorkspaceEdit, WorkspaceSnapshot } from "./api";
import WorkspacesPage from "./WorkspacesPage";

const APPS: InstalledApp[] = [
  { name: "Rider", app: { kind: "bundleId", id: "com.jetbrains.rider" } },
  { name: "Grab-it", app: { kind: "bundleId", id: "com.grabit.app" } },
  { name: "GarageBand", app: { kind: "bundleId", id: "com.apple.garageband10" } },
  { name: "OpenWhispr", app: { kind: "bundleId", id: "com.openwhispr.app" } },
  { name: "Calculator", app: { kind: "bundleId", id: "com.apple.calculator" } },
];

const FINDER = "com.apple.finder";
const UNKNOWN = "com.example.unknown";
const bundleRequests = (calls: CommandCall[]) => calls.filter((call) => call.cmd === "workspace_request"
  && (call.payload as { request: { kind: string } }).request.kind === "bundleNames");

const builtin = { id: "built-in-uuid", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 100, height: 80 } };

/** Applies a rule change the way `RuleChange::apply` does, for the fake backend. */
function apply(rules: AppRulesSnapshot, change: RuleChange): AppRulesSnapshot {
  const gone = (rule: AppRule) => change.apps.some((app) => sameRule(app, rule)) || (change.remove ?? []).some((app) => sameRule(app, rule));
  const target = change.rule === "floatOnWorkspace" ? "float" : change.rule === "excludeFromManagement" ? "exclude" : null;
  const next = { ...rules, float: rules.float.filter((rule) => !gone(rule)), exclude: rules.exclude.filter((rule) => !gone(rule)) };
  if (target) next[target] = [...next[target], ...change.apps.map((app) => ({ ...app, label: change.label ?? undefined }))];
  return { ...next, revision: `${rules.revision}+` };
}

function backend({ float = [], exclude = [], pending = [], problem = null, problems = [], last = APPS[0], managing = false, platform = "macos", loadError }: {
  float?: AppRule[];
  exclude?: AppRule[];
  pending?: PendingExclusionRelease[];
  problem?: string | null;
  problems?: string[];
  last?: InstalledApp | null;
  managing?: boolean;
  platform?: Platform;
  loadError?: string;
} = {}) {
  let rules: AppRulesSnapshot = { folder: "/test/nimble", revision: "r1", problem, float, exclude, pendingReleases: pending, problems };
  let fail: string | null = null;
  const status: ManagementStatus = managing
    ? { ownership: "manager", enabled: true, paused: false, permission: true, workspaceMode: "isolated", displays: [builtin], workspaces: [], pendingExclusionReleases: pending }
    : { ownership: "disabled", permission: true, displays: [builtin] };
  let snapshot: WorkspaceSnapshot = {
    folder: "/test/nimble", revision: "r1", upgraded: false, upgradeError: null, problem: null, notice: null, benches: [],
    overlay: "OpenWhispr", workspaces: [], status, mode: "isolated", tiling: null, leaderKeys: [],
  };
  const changes: RuleChange[] = [];
  const edits: WorkspaceEdit[] = [];
  const manages: Management[] = [];
  const calls = mockCommands({
    live_workspace_request: ({ request }) => {
      switch (request.kind) {
        case "load": return snapshot;
        case "status": return snapshot.status;
        case "edit":
          edits.push(request.edit);
          if (request.edit.kind === "overlay") snapshot = { ...snapshot, overlay: request.edit.app };
          return snapshot;
        case "manage":
          manages.push(request.action);
          return snapshot;
        default: return null;
      }
    },
    workspace_request: ({ request }) => {
      switch (request.kind) {
        case "apps": return APPS;
        case "bundleNames": return request.bundleIds.map((id) => id === FINDER ? "Finder" : null);
        case "appRules":
          if (loadError) throw loadError;
          return rules;
        case "lastApp": return last;
        case "saveAppRule":
          if (fail) throw fail;
          // Rule saves build on the page's newest revision, as setup saves do.
          expect(request.basedOn).toBe(snapshot.revision);
          changes.push(request.change);
          rules = apply(rules, request.change);
          snapshot = { ...snapshot, revision: rules.revision };
          return rules;
        default: return [];
      }
    },
  });
  return {
    calls, changes, edits, manages,
    fail: (error: string | null) => { fail = error; },
    /** Someone edited tiling.toml outside Nimble. */
    external: (next: Partial<AppRulesSnapshot>) => {
      rules = { ...rules, ...next, revision: "outside" };
      snapshot = { ...snapshot, revision: "outside" };
    },
    platform,
  };
}

async function openRules(platform: Platform = "macos") {
  render(<HostContext.Provider value={{ platform, wayland: false }}><WorkspacesPage /></HostContext.Provider>);
  fireEvent.click(await screen.findByRole("button", { name: /App rules/ }));
  return await screen.findByRole("heading", { name: "App rules" });
}

const last = <T,>(items: T[]) => items[items.length - 1];
const list = () => screen.getByRole("list", { name: "App rules" });
const rows = () => within(list()).getAllByRole("listitem").map((row) => row.textContent);
const ruleButton = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}: .*Change rule$`) });

beforeEach(() => forgetInstalledApps());

describe("App rules", () => {
  it("lists rules with their IDs, counts and plain-language meanings", async () => {
    backend({
      float: [{ bundleId: "com.jetbrains.rider" }, { appName: "Calculator" }],
      exclude: [{ bundleId: "com.grabit.app", label: "Grab-it" }, { bundleId: "com.grabit.helper", label: "Grab-it" }, { exe: "grab.exe" }],
    });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(screen.getByText("3 rules on this Mac. Apps without a rule use the Workspace layout.")).toBeInTheDocument();
    expect(screen.getByText("com.grabit.app · com.grabit.helper")).toBeInTheDocument();
    expect(screen.getByText("name: Calculator")).toBeInTheDocument();
    expect(ruleButton("Rider")).toHaveTextContent("Floats");
    expect(ruleButton("Grab-it")).toHaveTextContent("Excluded");
    expect(screen.getByText(/1 rule here is for another computer/)).toBeInTheDocument();
    expect(screen.getByText("Skips automatic placement. On macOS, you can still send its windows to another Workspace.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "All 3" })).toBeChecked();
    expect(screen.getByRole("button", { name: /App rules.*3 rules/ })).toBeInTheDocument();
  });

  it("names missing bundles in one batch and leaves their stored rules alone", async () => {
    const fake = backend({
      float: [{ bundleId: FINDER }, { bundleId: "com.apple.calculator", label: "com.apple.calculator" }, { bundleId: UNKNOWN }],
      exclude: [{ bundleId: FINDER, label: FINDER }],
    });
    await openRules();
    expect(await screen.findByRole("button", { name: "Finder: Float on its Workspace. Change rule" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Finder: Exclude from management. Change rule" })).toBeVisible();
    expect(within(list()).getAllByText("Fi")).toHaveLength(2);
    expect(ruleButton("Calculator")).toBeVisible();
    expect(within(list()).getByText(UNKNOWN, { selector: "strong" })).toBeVisible();
    expect(bundleRequests(fake.calls)).toEqual([
      { cmd: "workspace_request", payload: { request: { kind: "bundleNames", bundleIds: [FINDER, UNKNOWN] } } },
    ]);
    expect(fake.changes).toEqual([]);
  });

  it("keeps custom names and shared groups even when a label matches one member's bundle ID", async () => {
    const fake = backend({
      float: [{ bundleId: FINDER, label: FINDER }, { bundleId: "com.example.helper", label: FINDER }],
      exclude: [{ bundleId: FINDER, label: "File browser" }],
    });
    await openRules();
    expect(await screen.findByText(FINDER + " · com.example.helper")).toBeVisible();
    expect(ruleButton("File browser")).toBeVisible();
    expect(within(list()).getByText(FINDER, { selector: "strong" })).toBeVisible();
    expect(bundleRequests(fake.calls)).toEqual([]);
  });

  it("resolves Finder on manual entry and leaves picker searches on the catalog", async () => {
    const fake = backend({ last: null });
    await openRules();
    fireEvent.click(screen.getByRole("button", { name: "Add rule" }));
    const search = screen.getByRole("searchbox", { name: "Search installed apps" });
    fireEvent.change(search, { target: { value: "finder" } });
    expect(await screen.findByText(/No installed app matches “finder”/)).toBeVisible();
    fireEvent.change(search, { target: { value: "calc" } });
    expect(await screen.findByRole("button", { name: /Calculator/ })).toBeVisible();
    expect(bundleRequests(fake.calls)).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Can’t find it? Enter its bundle ID or name" }));
    fireEvent.change(screen.getByRole("textbox", { name: "ID or name" }), { target: { value: FINDER } });
    fireEvent.click(screen.getByRole("button", { name: "Choose" }));
    const rule = await screen.findByRole("dialog", { name: "Rule for Finder" });
    fireEvent.click(within(rule).getByRole("radio", { name: /Float on its Workspace/ }));
    fireEvent.click(within(rule).getByRole("button", { name: "Add rule" }));
    expect(await screen.findByRole("button", { name: "Finder: Float on its Workspace. Change rule" })).toBeVisible();
    expect(within(list()).getByText("Fi")).toBeVisible();
    expect(fake.changes).toEqual([{ label: "Finder", apps: [{ bundleId: FINDER }], rule: "floatOnWorkspace" }]);
    expect(bundleRequests(fake.calls)).toEqual([
      { cmd: "workspace_request", payload: { request: { kind: "bundleNames", bundleIds: [FINDER] } } },
    ]);
  });

  it("filters by text and rule, and says when nothing matches", async () => {
    backend({ float: [{ bundleId: "com.jetbrains.rider" }], exclude: [{ bundleId: "com.grabit.app" }] });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(screen.getByRole("radio", { name: "Excluded 1" }));
    expect(rows()).toEqual([expect.stringContaining("Grab-it")]);
    fireEvent.change(screen.getByRole("searchbox", { name: "Filter rules" }), { target: { value: "rider" } });
    expect(screen.getByText("No rules match.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Clear filter" }));
    expect(screen.getByRole("searchbox", { name: "Filter rules" })).toHaveFocus();
    expect(screen.getByRole("searchbox", { name: "Filter rules" })).toHaveValue("");
    expect(rows()).toHaveLength(2);
  });

  it("offers the app used last, then adds Float with plain consequences", async () => {
    const fake = backend();
    await openRules();
    expect(await screen.findByRole("heading", { name: "No app rules yet" })).toBeVisible();
    expect(screen.queryByRole("searchbox", { name: "Filter rules" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "All 0" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add rule" }));
    const dialog = await screen.findByRole("dialog", { name: "Add rule" });
    fireEvent.click(await within(dialog).findByRole("button", { name: "Choose Rider" }));
    const rule = await screen.findByRole("dialog", { name: "Rule for Rider" });
    fireEvent.click(within(rule).getByText("What each rule means"));
    expect(within(rule).getByText("Exclude from management takes priority over Float on its Workspace and saved Bench placements.")).toBeVisible();
    // Add rule offers only Float and Exclude.
    expect(within(rule).getAllByRole("radio").map((radio) => radio.getAttribute("value"))).toEqual(["float", "exclude"]);
    expect(within(rule).getByRole("button", { name: "Add rule" })).toBeDisabled();
    expect(within(rule).getByText("Applies within a second. No window moves until management is on.")).toBeInTheDocument();
    fireEvent.click(within(rule).getByRole("radio", { name: /Float on its Workspace/ }));
    expect(within(rule).getByRole("row", { name: /Bench places it/ })).toHaveTextContent("Keeps size");
    fireEvent.click(within(rule).getByRole("button", { name: "Add rule" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(fake.changes).toEqual([{ label: "Rider", apps: [{ bundleId: "com.jetbrains.rider" }], rule: "floatOnWorkspace" }]);
    await waitFor(() => expect(ruleButton("Rider")).toHaveFocus());
    expect(screen.getByText("Rider: Floats.")).toBeInTheDocument();
  });

  it("searches installed apps with the keyboard and shows the rule each already has", async () => {
    const fake = backend({ exclude: [{ bundleId: "com.grabit.app" }], last: null });
    await openRules();
    fireEvent.click(await screen.findByRole("button", { name: "Add rule" }));
    const dialog = await screen.findByRole("dialog", { name: "Add rule" });
    expect(within(dialog).queryByText(/The app you used last/)).not.toBeInTheDocument();
    const search = within(dialog).getByRole("searchbox", { name: "Search installed apps" });
    fireEvent.change(search, { target: { value: "ga" } });
    expect(await within(dialog).findByRole("button", { name: /GarageBand/ })).toHaveTextContent("No rule");
    fireEvent.change(search, { target: { value: "grabbit" } });
    expect(within(dialog).getByText("No installed app matches “grabbit”. Check the spelling, or enter its ID by hand.")).toBeInTheDocument();
    fireEvent.change(search, { target: { value: "g" } });
    expect(within(dialog).getByRole("button", { name: /Grab-it/ })).toHaveTextContent("Excluded");
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "ArrowDown" });
    expect(search).toHaveFocus();
    expect(search).toHaveAttribute("aria-activedescendant", within(dialog).getByRole("button", { name: /GarageBand/ }).id);
    fireEvent.keyDown(search, { key: "Enter" });
    const rule = await screen.findByRole("dialog", { name: "Rule for GarageBand" });
    fireEvent.click(within(rule).getByRole("radio", { name: /Exclude from management/ }));
    fireEvent.click(within(rule).getByRole("button", { name: "Add rule" }));
    await waitFor(() => expect(fake.changes).toHaveLength(1));
    expect(fake.changes[0]).toEqual({ label: "GarageBand", apps: [{ bundleId: "com.apple.garageband10" }], rule: "excludeFromManagement" });
  });

  it("opens an existing rule to change instead of adding a duplicate, then moves Rider from Float to Exclude", async () => {
    const fake = backend({ float: [{ bundleId: "com.jetbrains.rider" }] });
    await openRules();
    fireEvent.click(await screen.findByRole("button", { name: "Add rule" }));
    fireEvent.click(await screen.findByRole("button", { name: "Choose Rider" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Rider already has a rule: Floats. Change it here.")).toBeInTheDocument();
    const editor = screen.getByRole("group", { name: "Rule for Rider" });
    expect(within(editor).getByRole("radio", { name: /Float on its Workspace/ })).toHaveFocus();
    expect(within(editor).getAllByRole("radio")).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.click(within(editor).getByRole("radio", { name: /Exclude from management/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(ruleButton("Rider")).toHaveTextContent("Excluded"));
    expect(fake.changes).toEqual([{ label: "Rider", apps: [{ bundleId: "com.jetbrains.rider" }], rule: "excludeFromManagement" }]);
    expect(ruleButton("Rider")).toHaveFocus();
    expect(screen.getByRole("radio", { name: "Floats 0" })).toBeInTheDocument();
  });

  it("adds a duplicate ID by hand as the existing rule, and both Grab-it IDs to one row", async () => {
    const fake = backend({ float: [{ bundleId: "com.jetbrains.rider" }] });
    await openRules();
    fireEvent.click(await screen.findByRole("button", { name: "Add rule" }));
    fireEvent.click(screen.getByRole("button", { name: "Can’t find it? Enter its bundle ID or name" }));
    fireEvent.change(screen.getByRole("textbox", { name: "ID or name" }), { target: { value: "com.jetbrains.rider" } });
    expect(screen.getByRole("combobox", { name: "Saved as" })).toHaveValue("bundleId");
    fireEvent.click(screen.getByRole("button", { name: "Choose" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("group", { name: "Rule for Rider" })).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("group", { name: "Rule for Rider" }), { key: "Escape" });
    await waitFor(() => expect(ruleButton("Rider")).toHaveFocus());

    fireEvent.click(screen.getByRole("button", { name: "Add rule" }));
    fireEvent.change(await screen.findByRole("searchbox", { name: "Search installed apps" }), { target: { value: "grab" } });
    fireEvent.click(await screen.findByRole("button", { name: /Grab-it/ }));
    const grabit = await screen.findByRole("dialog", { name: "Rule for Grab-it" });
    fireEvent.click(within(grabit).getByRole("radio", { name: /Exclude/ }));
    fireEvent.click(within(grabit).getByRole("button", { name: "Add rule" }));
    await waitFor(() => expect(ruleButton("Grab-it")).toHaveFocus());

    fireEvent.click(ruleButton("Grab-it"));
    fireEvent.change(screen.getByRole("textbox", { name: "Add another ID to Grab-it, such as a helper app" }), { target: { value: "com.grabit.helper" } });
    fireEvent.click(screen.getByRole("button", { name: "Add ID" }));
    await waitFor(() => expect(screen.getByText("com.grabit.app · com.grabit.helper")).toBeInTheDocument());
    expect(last(fake.changes)).toEqual({
      label: "Grab-it",
      apps: [{ bundleId: "com.grabit.app" }, { bundleId: "com.grabit.helper" }],
      rule: "excludeFromManagement",
    });
    expect(rows()).toHaveLength(2);

    // Removing one ID keeps the rest of the app's rule.
    fireEvent.click(ruleButton("Grab-it"));
    fireEvent.click(screen.getByRole("button", { name: "Remove com.grabit.helper from Grab-it" }));
    await waitFor(() => expect(screen.queryByText("com.grabit.app · com.grabit.helper")).not.toBeInTheDocument());
    expect(last(fake.changes)).toEqual({
      label: "Grab-it", apps: [{ bundleId: "com.grabit.app" }], rule: "excludeFromManagement", remove: [{ bundleId: "com.grabit.helper", label: "Grab-it" }],
    });
  });

  it("removes a rule with Use Workspace layout and moves focus to Add rule", async () => {
    const fake = backend({ float: [{ bundleId: "com.jetbrains.rider" }] });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(1));
    fireEvent.click(ruleButton("Rider"));
    fireEvent.click(screen.getByRole("radio", { name: /Use Workspace layout/ }));
    fireEvent.click(screen.getByRole("button", { name: "Remove rule" }));
    expect(await screen.findByRole("heading", { name: "No app rules yet" })).toBeVisible();
    expect(fake.changes).toEqual([{ label: "Rider", apps: [{ bundleId: "com.jetbrains.rider" }], rule: "useWorkspaceLayout" }]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Add rule" })).toHaveFocus());
    expect(screen.getByText("Removed the rule for Rider. It uses the Workspace layout.")).toBeInTheDocument();
  });

  it("follows changes made outside Nimble and shows a refused save", async () => {
    const fake = backend({ float: [{ bundleId: "com.jetbrains.rider" }] });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(1));
    fake.external({ exclude: [{ bundleId: "us.zoom.xos" }] });
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "outside" }));
    await waitFor(() => expect(rows()).toHaveLength(2));
    fake.fail("The configuration changed outside Nimble. Reload it before saving.");
    fireEvent.click(ruleButton("Rider"));
    fireEvent.click(screen.getByRole("radio", { name: /Exclude from management/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText(/changed outside Nimble/)).toBeInTheDocument();
    expect(within(screen.getByRole("heading", { name: "App rules" }).parentElement!).getByText("Changes not saved.")).toBeVisible();
    // The editor stays open with the choice, so nothing is lost.
    expect(screen.getByRole("radio", { name: /Exclude from management/ })).toBeChecked();
  });

  it("does not report a rules read failure as an unsaved edit", async () => {
    backend({ loadError: "Cannot read app rules" });
    await openRules();
    expect(await screen.findByText("Cannot read app rules")).toBeVisible();
    expect(within(screen.getByRole("heading", { name: "App rules" }).parentElement!).getByText("Changes save as you go.")).toBeVisible();
    expect(screen.queryByText("Changes not saved.")).not.toBeInTheDocument();
  });

  it("never shows an excluded parked app as released early", async () => {
    const releasing: PendingExclusionRelease = { bundleId: "com.grabit.app", appName: "Grab-it", workspace: "Chat", state: "releasing" };
    const fake = backend({
      exclude: [{ bundleId: "com.grabit.app" }, { bundleId: "us.zoom.xos" }],
      pending: [releasing, { bundleId: "us.zoom.xos", appName: "zoom.us", workspace: "Chat", state: "blocked", reason: "The window is minimised." }],
      managing: true,
    });
    await openRules();
    expect(await screen.findByText(/1 parked window is coming back into view first\. Nimble still manages it until then\./)).toBeInTheDocument();
    const blocked = screen.getByRole("alert");
    expect(blocked).toHaveTextContent("Not released yet · A window didn’t come back from Chat. The window is minimised.");
    fireEvent.click(within(blocked).getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(fake.manages).toEqual(["retryRelease"]));
    await waitFor(() => expect(within(blocked).getByRole("button", { name: "Bring all windows back" })).toBeEnabled());
    fireEvent.click(within(blocked).getByRole("button", { name: "Bring all windows back" }));
    await waitFor(() => expect(fake.manages).toEqual(["retryRelease", "recover"]));
  });

  it("keeps a blocked release on the page when a filter hides its rule", async () => {
    backend({
      float: [{ bundleId: "com.jetbrains.rider" }],
      exclude: [{ bundleId: "us.zoom.xos" }],
      pending: [{ bundleId: "us.zoom.xos", appName: "zoom.us", workspace: "Chat", state: "blocked", reason: "The window is minimised." }],
      managing: true,
    });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    fireEvent.click(screen.getByRole("radio", { name: "Floats 1" }));
    expect(rows()).toEqual([expect.stringContaining("Rider")]);
    const blocked = screen.getByRole("alert");
    expect(blocked).toHaveTextContent("Not released yet · A window didn’t come back from Chat.");
    expect(within(blocked).getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });

  it("locks editing and says why when tiling.toml can't be read, and lists rules that match nothing", async () => {
    backend({
      float: [{ bundleId: "com.jetbrains.rider" }],
      problem: "tiling.toml has a problem on line 3. Nimble is using the rules from its last good copy.",
      problems: ["[[exclude]] rule 2: Each app rule needs an app identity."],
    });
    await openRules();
    expect(await screen.findByText(/Nimble is using the rules from its last good copy/)).toBeInTheDocument();
    expect(screen.getByText("A rule in tiling.toml matches nothing")).toBeInTheDocument();
    expect(screen.getByText("[[exclude]] rule 2: Each app rule needs an app identity.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add rule" })).toBeDisabled();
    expect(ruleButton("Rider")).toBeDisabled();
    expect(within(screen.getByRole("heading", { name: "App rules" }).parentElement!).getByText("Saving unavailable.")).toBeVisible();
  });

  it("changes or turns off the overlay app", async () => {
    const fake = backend();
    await openRules();
    expect(await screen.findByText("OpenWhispr follows focus")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Change app" }));
    fireEvent.change(screen.getByRole("searchbox", { name: "Search apps" }), { target: { value: "garage" } });
    fireEvent.click(await screen.findByRole("button", { name: /GarageBand/ }));
    await waitFor(() => expect(fake.edits).toEqual([{ kind: "overlay", app: "com.apple.garageband10" }]));
    expect(await screen.findByText("GarageBand follows focus")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Turn off" }));
    expect(await screen.findByText("No overlay app")).toBeInTheDocument();
    expect(last(fake.edits)).toEqual({ kind: "overlay", app: "" });
  });

  it("queues rule saves with the other setup saves, so the next save builds on the new rules", async () => {
    const fake = backend({ float: [{ bundleId: "com.jetbrains.rider" }] });
    await openRules();
    await waitFor(() => expect(rows()).toHaveLength(1));
    fireEvent.click(ruleButton("Rider"));
    fireEvent.click(screen.getByRole("radio", { name: /Use Workspace layout/ }));
    fireEvent.click(screen.getByRole("button", { name: "Remove rule" }));
    // Turning off the overlay at once waits for the rule save and the reload after it.
    fireEvent.click(screen.getByRole("button", { name: "Turn off" }));
    expect(await screen.findByText("No overlay app")).toBeInTheDocument();
    expect(fake.changes).toHaveLength(1);
    const edits = fake.calls.filter((call) => call.cmd === "live_workspace_request"
      && (call.payload as { request: { kind: string } }).request.kind === "edit");
    expect(edits).toEqual([{ cmd: "live_workspace_request", payload: { request: { kind: "edit", folder: "/test/nimble", basedOn: "r1+", edit: { kind: "overlay", app: "" } } } }]);
  });

  it("names IDs by hand the way each platform matches them", async () => {
    const fake = backend({ last: null, platform: "linux" });
    await openRules("linux");
    fireEvent.click(await screen.findByRole("button", { name: "Add rule" }));
    fireEvent.click(screen.getByRole("button", { name: "Can’t find it? Enter its desktop entry ID or window class" }));
    fireEvent.change(screen.getByRole("textbox", { name: "ID or name" }), { target: { value: "jetbrains-rider" } });
    expect(screen.getByRole("combobox", { name: "Saved as" })).toHaveValue("wmClass");
    fireEvent.click(screen.getByRole("button", { name: "Choose" }));
    const rule = await screen.findByRole("dialog", { name: "Rule for jetbrains-rider" });
    fireEvent.click(within(rule).getByRole("radio", { name: /Float/ }));
    fireEvent.click(within(rule).getByRole("button", { name: "Add rule" }));
    await waitFor(() => expect(fake.changes).toEqual([{ label: "jetbrains-rider", apps: [{ wmClass: "jetbrains-rider" }], rule: "floatOnWorkspace" }]));
    expect(await screen.findByText(/Rules match this computer’s desktop entry IDs or window classes\./)).toBeInTheDocument();
  });
});

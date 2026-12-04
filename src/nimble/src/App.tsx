import "./App.css";
import { listen } from "@tauri-apps/api/event";
import { BAR_OPEN_PAGE_EVENT, BAR_OPEN_WORKSPACES_EVENT } from "./bar/api";
import BarPage from "./bar/BarPage";
import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { HostContext, type Host } from "./app/platform";
import { OpenAppRulesContext } from "./app/openAppRules";
import { OpenSettingsContext, type SettingsSection } from "./app/openSettings";
import Settings from "./app/Settings";
import Toolbar, { type View } from "./app/Toolbar";
import { ToastProvider } from "./app/toasts";
import FocusPage from "./focus/FocusPage";
import { textSizeStep } from "./app/textSize";
import UpdateDialog from "./app/UpdateDialog";
import { useTextSize } from "./app/useTextSize";
import { useUpdates } from "./app/useUpdates";
import WorkspacesPage from "./live-workspaces/WorkspacesPage";
import { remember, remembered } from "./leader/storage";
import LeaderPage, { type LeaderFocus } from "./leader/LeaderPage";
import SaveBar from "./leader/SaveBar";
import { LeadersContext, useLeaderStore } from "./leader/useLeaders";
import { setupDismissed } from "./onboarding/dismissed";
import FirstRun from "./onboarding/FirstRun";
import type { SetupExisting } from "./onboarding/steps";
import { runtime } from "./runtime/api";
import { workspace } from "./workspace/api";
import { useLanded } from "./workspace/useLanded";
import { WorkspacesContext, useWorkspaceStore } from "./workspace/useWorkspaces";
import WorkspacePage from "./workspace/WorkspacePage";

/** The toolbar's places, left to right; a view slides in from the side it sits on. */
const ORDER: View[] = ["live-workspaces", "workspaces", "leaders", "focus", "bar"];

/** The main window: a toolbar, Benches, Leader Cuts, Focus or the Bar, and Settings in a dialog. */
function App() {
  const [host, setHost] = useState<Host>({ platform: "macos", wayland: false });
  const workspaces = useWorkspaceStore();
  const landed = useLanded();
  const leaders = useLeaderStore();
  const [view, setView] = useState<View>(() => ORDER.find((view) => view === remembered("nimble.view")) ?? "live-workspaces");
  const [from, setFrom] = useState(0);
  const [settings, setSettings] = useState<SettingsSection | null>(null);
  // Setup opens on a computer that has not finished or skipped it, even when
  // the folder already has files (a linked dotfiles folder is not new). What
  // exists is noted once, when it opens, so a step never vanishes mid-setup.
  const [setup, setSetup] = useState<SetupExisting | null>(null);
  const [setupDecided, setSetupDecided] = useState(false);
  if (!setupDecided && leaders.config !== null && workspaces.snapshot !== null) {
    setSetupDecided(true);
    if (!setupDismissed()) setSetup({ leader: leaders.config.leaders.length > 0, workspace: workspaces.profiles.length > 0 });
  }
  const updates = useUpdates();
  const textSize = useTextSize();
  const [focus, setFocus] = useState<LeaderFocus | null>(null);
  const [focusCount, setFocusCount] = useState(0);

  useEffect(() => {
    runtime({ kind: "platform" }).then((platform) => setHost((current) => ({ ...current, platform }))).catch(() => {});
    workspace({ kind: "displays" }).then((displays) => setHost((current) => ({ ...current, wayland: displays.wayland }))).catch(() => {});
  }, []);

  // ⌘ , on macOS and Ctrl , elsewhere open Settings; with +, - and 0 they change the text size.
  const stepText = textSize.step;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const macos = host.platform === "macos";
      const modifier = macos ? event.metaKey : event.ctrlKey;
      if (modifier && event.key === ",") {
        event.preventDefault();
        setSettings((current) => current ?? "general");
        return;
      }
      // A field recording a key press has it already.
      const step = event.defaultPrevented ? null : textSizeStep(event, macos);
      if (step) {
        event.preventDefault();
        void stepText(step);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [host.platform, stepText]);

  // Set while the Workspaces page was opened to show App rules.
  const [startRules, setStartRules] = useState(false);
  const go = useCallback((next: View) => {
    setStartRules(false);
    remember("nimble.view", next);
    setView((current) => {
      if (current !== next) setFrom(ORDER.indexOf(next) > ORDER.indexOf(current) ? 14 : -14);
      return next;
    });
  }, []);

  useEffect(() => {
    if (host.platform !== "macos") return;
    const stop = listen(BAR_OPEN_WORKSPACES_EVENT, () => {
      setSettings(null);
      go("live-workspaces");
    }, { target: "main" });
    const stopPage = listen(BAR_OPEN_PAGE_EVENT, () => {
      setSettings(null);
      go("bar");
    }, { target: "main" });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
      void stopPage.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [go, host.platform]);
  // The Bar page exists only on macOS.
  const shown: View = view === "bar" && host.platform !== "macos" ? "live-workspaces" : view;

  const openSettings = useCallback((section: SettingsSection = "general") => setSettings(section), []);
  // Each request opens App rules once, even when the Workspaces page is already showing.
  const [rulesRequest, setRulesRequest] = useState(0);
  const openAppRules = useCallback(() => {
    go("live-workspaces");
    setStartRules(true);
    setRulesRequest((n) => n + 1);
  }, [go]);

  const showLeader = useCallback((next: LeaderFocus) => {
    setFocus(next);
    setFocusCount((n) => n + 1);
    go("leaders");
  }, [go]);

  return (
    <HostContext.Provider value={host}>
      <WorkspacesContext.Provider value={workspaces}>
        <LeadersContext.Provider value={leaders}>
          <OpenSettingsContext.Provider value={openSettings}>
          <OpenAppRulesContext.Provider value={openAppRules}>
          <div className={`app${leaders.dirty ? " dirty" : ""}`}>
            <ToastProvider>
              <Toolbar view={shown} onView={go} onLeader={(leaderId) => showLeader({ leaderId })} onSettings={() => openSettings()} updates={updates} onUpdates={() => openSettings("updates")} landed={landed} />
              <main className="content">
                <div key={shown} className="view enter" style={{ "--from": `${from}px` } as CSSProperties}>
                  {shown === "live-workspaces" ? <WorkspacesPage key={rulesRequest} start={startRules ? "rules" : null} /> : shown === "workspaces" ? <WorkspacePage onShowLeader={showLeader} /> : shown === "focus" ? <FocusPage /> : shown === "bar" ? <BarPage /> : <LeaderPage key={focusCount} focus={focus} />}
                </div>
              </main>
              {setup && (
                <FirstRun existing={setup} onDone={(next) => {
                  setSetup(null);
                  go(next);
                }} />
              )}
              <SaveBar />
              {settings && <Settings section={settings} onSection={setSettings} onClose={() => setSettings(null)} updates={updates} textSize={textSize} />}
              {updates.dialog && <UpdateDialog updates={updates} />}
            </ToastProvider>
          </div>
          </OpenAppRulesContext.Provider>
          </OpenSettingsContext.Provider>
        </LeadersContext.Provider>
      </WorkspacesContext.Provider>
    </HostContext.Provider>
  );
}

export default App;

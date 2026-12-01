import "./App.css";
import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { HostContext, type Host } from "./app/platform";
import { OpenSettingsContext, type SettingsSection } from "./app/openSettings";
import Settings from "./app/Settings";
import Toolbar, { type View } from "./app/Toolbar";
import { ToastProvider } from "./app/toasts";
import { textSizeStep } from "./app/textSize";
import UpdateDialog from "./app/UpdateDialog";
import { useTextSize } from "./app/useTextSize";
import { useUpdates } from "./app/useUpdates";
import LeaderPage, { type LeaderFocus } from "./leader/LeaderPage";
import SaveBar from "./leader/SaveBar";
import { LeadersContext, useLeaderStore } from "./leader/useLeaders";
import { setupDismissed } from "./onboarding/dismissed";
import FirstRun from "./onboarding/FirstRun";
import { runtime } from "./runtime/api";
import { workspace } from "./workspace/api";
import { useLanded } from "./workspace/useLanded";
import { WorkspacesContext, useWorkspaceStore } from "./workspace/useWorkspaces";
import WorkspacePage from "./workspace/WorkspacePage";

/** The main window: a toolbar, Workspaces or Leader Cuts, and Settings in a dialog. */
function App() {
  const [host, setHost] = useState<Host>({ platform: "macos", wayland: false });
  const workspaces = useWorkspaceStore();
  const landed = useLanded();
  const leaders = useLeaderStore();
  const [view, setView] = useState<View>("workspaces");
  const [from, setFrom] = useState(0);
  const [settings, setSettings] = useState<SettingsSection | null>(null);
  const [firstRun, setFirstRun] = useState(false);
  const updates = useUpdates();
  const textSize = useTextSize();
  const [focus, setFocus] = useState<LeaderFocus | null>(null);
  const [focusCount, setFocusCount] = useState(0);

  useEffect(() => {
    runtime({ kind: "platform" }).then((platform) => setHost((current) => ({ ...current, platform }))).catch(() => {});
    workspace({ kind: "displays" }).then((displays) => setHost((current) => ({ ...current, wayland: displays.wayland }))).catch(() => {});
    // Setup opens while there is no configuration, unless it was finished or skipped here before.
    runtime({ kind: "firstRun" }).then((first) => setFirstRun(first && !setupDismissed())).catch(() => {});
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

  const go = useCallback((next: View) => {
    setView((current) => {
      if (current !== next) setFrom(next === "leaders" ? 14 : -14);
      return next;
    });
  }, []);

  const openSettings = useCallback((section: SettingsSection = "general") => setSettings(section), []);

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
          <div className={`app${leaders.dirty ? " dirty" : ""}`}>
            <ToastProvider>
              <Toolbar view={view} onView={go} onLeader={(leaderId) => showLeader({ leaderId })} onSettings={() => openSettings()} updates={updates} onUpdates={() => openSettings("updates")} landed={landed} />
              <main className="content">
                <div key={view} className="view enter" style={{ "--from": `${from}px` } as CSSProperties}>
                  {view === "workspaces" ? <WorkspacePage onShowLeader={showLeader} /> : <LeaderPage key={focusCount} focus={focus} />}
                </div>
              </main>
              {firstRun && (
                <FirstRun onDone={(next) => {
                  setFirstRun(false);
                  go(next);
                }} />
              )}
              <SaveBar />
              {settings && <Settings section={settings} onSection={setSettings} onClose={() => setSettings(null)} updates={updates} textSize={textSize} />}
              {updates.dialog && <UpdateDialog updates={updates} />}
            </ToastProvider>
          </div>
          </OpenSettingsContext.Provider>
        </LeadersContext.Provider>
      </WorkspacesContext.Provider>
    </HostContext.Provider>
  );
}

export default App;

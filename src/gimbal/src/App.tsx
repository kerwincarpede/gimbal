import "./App.css";
import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { HostContext, type Host } from "./app/platform";
import { OpenSettingsContext, type SettingsSection } from "./app/openSettings";
import Settings from "./app/Settings";
import Toolbar, { type View } from "./app/Toolbar";
import { ToastProvider } from "./app/toasts";
import UpdatePrompt from "./app/UpdatePrompt";
import { findUpdate, type AvailableUpdate } from "./app/updates";
import LeaderPage, { type LeaderFocus } from "./leader/LeaderPage";
import SaveBar from "./leader/SaveBar";
import { LeadersContext, useLeaderStore } from "./leader/useLeaders";
import FirstRun from "./onboarding/FirstRun";
import { runtime } from "./runtime/api";
import { workspace } from "./workspace/api";
import { WorkspacesContext, useWorkspaceStore } from "./workspace/useWorkspaces";
import WorkspacePage from "./workspace/WorkspacePage";

/** The main window: a toolbar, Workspaces or Leader Cuts, and Settings in a dialog. */
function App() {
  const [host, setHost] = useState<Host>({ platform: "macos", wayland: false });
  const workspaces = useWorkspaceStore();
  const leaders = useLeaderStore();
  const [view, setView] = useState<View>("workspaces");
  const [from, setFrom] = useState(0);
  const [settings, setSettings] = useState<SettingsSection | null>(null);
  const [firstRun, setFirstRun] = useState(false);
  const [update, setUpdate] = useState<AvailableUpdate | null>(null);
  const [offered, setOffered] = useState<string | null>(null);
  const [focus, setFocus] = useState<LeaderFocus | null>(null);
  const [focusCount, setFocusCount] = useState(0);

  useEffect(() => {
    runtime({ kind: "platform" }).then((platform) => setHost((current) => ({ ...current, platform }))).catch(() => {});
    workspace({ kind: "displays" }).then((displays) => setHost((current) => ({ ...current, wayland: displays.wayland }))).catch(() => {});
    runtime({ kind: "firstRun" }).then(setFirstRun).catch(() => {});
  }, []);

  // Checked once at startup. findUpdate never rejects: a failed check offers nothing.
  useEffect(() => {
    let current = true;
    void findUpdate().then((found) => {
      if (!current) return;
      setUpdate(found);
      setOffered(found?.version ?? null);
    });
    return () => {
      current = false;
    };
  }, []);

  // ⌘ , on macOS and Ctrl , elsewhere open Settings.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const modifier = host.platform === "macos" ? event.metaKey : event.ctrlKey;
      if (modifier && event.key === ",") {
        event.preventDefault();
        setSettings((current) => current ?? "general");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [host.platform]);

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
              {firstRun ? (
                <FirstRun onDone={(next) => {
                  setFirstRun(false);
                  if (next) go(next);
                }} />
              ) : (
                <>
                  <Toolbar view={view} onView={go} onLeader={(leaderId) => showLeader({ leaderId })} onSettings={() => openSettings()} />
                  <main className="content">
                    <div key={view} className="view enter" style={{ "--from": `${from}px` } as CSSProperties}>
                      {view === "workspaces" ? <WorkspacePage onShowLeader={showLeader} /> : <LeaderPage key={focusCount} focus={focus} />}
                    </div>
                  </main>
                </>
              )}
              <SaveBar />
              {settings && <Settings section={settings} onSection={setSettings} onClose={() => setSettings(null)} update={offered} />}
              {update && <UpdatePrompt update={update} onClose={() => setUpdate(null)} />}
            </ToastProvider>
          </div>
          </OpenSettingsContext.Provider>
        </LeadersContext.Provider>
      </WorkspacesContext.Provider>
    </HostContext.Provider>
  );
}

export default App;

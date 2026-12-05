import "./App.css";
import { listen } from "@tauri-apps/api/event";
import { BAR_OPEN_PAGE_EVENT, BAR_OPEN_WORKSPACES_EVENT } from "./bar/api";
import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { HostContext, type Host } from "./app/platform";
import { OpenAppRulesContext } from "./app/openAppRules";
import { OpenSettingsContext, type SettingsSection } from "./app/openSettings";
import Settings from "./app/Settings";
import Toolbar, { type View } from "./app/Toolbar";
import { ToastProvider } from "./app/toasts";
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

const ORDER: View[] = ["live-workspaces", "workspaces", "leaders"];

type Start = "rules" | "bar" | "focus" | null;

/** A saved Focus or Bar view opens Workspaces with that part selected. */
function savedStart(): Start {
  const saved = remembered("nimble.view");
  return saved === "focus" || saved === "bar" ? saved : null;
}

function App() {
  const [host, setHost] = useState<Host>({ platform: "macos", wayland: false });
  const workspaces = useWorkspaceStore();
  const landed = useLanded();
  const leaders = useLeaderStore();
  const [view, setView] = useState<View>(() => ORDER.find((view) => view === remembered("nimble.view")) ?? "live-workspaces");
  const [rulesRequest, setRulesRequest] = useState(0);
  const [from, setFrom] = useState(0);
  const [settings, setSettings] = useState<SettingsSection | null>(null);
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
      const step = event.defaultPrevented ? null : textSizeStep(event, macos);
      if (step) {
        event.preventDefault();
        void stepText(step);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [host.platform, stepText]);

  const [start, setStart] = useState<Start>(savedStart);
  useEffect(() => {
    // Use an old Focus or Bar view once; later launches keep the remembered map selection.
    if (savedStart()) remember("nimble.view", "live-workspaces");
  }, []);
  const go = useCallback((next: View) => {
    setStart(null);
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
      go("live-workspaces");
      setStart("bar");
      setRulesRequest((n) => n + 1);
    }, { target: "main" });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
      void stopPage.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [go, host.platform]);
  const shown: View = view;

  const openSettings = useCallback((section: SettingsSection = "general") => setSettings(section), []);
  const openAppRules = useCallback(() => {
    go("live-workspaces");
    setStart("rules");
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
                  {shown === "live-workspaces" ? <WorkspacesPage key={rulesRequest} start={start === "bar" && host.platform !== "macos" ? null : start} /> : shown === "workspaces" ? <WorkspacePage onShowLeader={showLeader} /> : <LeaderPage key={focusCount} focus={focus} />}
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

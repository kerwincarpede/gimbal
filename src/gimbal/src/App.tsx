import "./App.css";
import { useEffect, useState } from "react";
import { appInfo, type AppInfo } from "./app/api";
import GimbalMark from "./app/GimbalMark";
import LeaderPage from "./leader/LeaderPage";
import WorkspacePage from "./workspace/WorkspacePage";
import UpdatePrompt from "./app/UpdatePrompt";
import { findUpdate, type AvailableUpdate } from "./app/updates";

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [update, setUpdate] = useState<AvailableUpdate | null>(null);

  useEffect(() => {
    appInfo()
      .then(setInfo)
      // Without the backend's answer the footer stays empty; nothing else depends on it.
      .catch(() => {});
  }, []);

  // Checked once at startup. findUpdate never rejects: a failed check offers nothing.
  useEffect(() => {
    let current = true;
    void findUpdate().then((found) => {
      if (current) setUpdate(found);
    });
    return () => {
      current = false;
    };
  }, []);

  return (
    <main className="window">
      <section className="welcome">
        <GimbalMark />
        <h1>Gimbal</h1>
        <p className="tagline">Cross-platform workspace and profile manager</p>
      </section>
      <WorkspacePage />
      <LeaderPage />
      <footer className="footer" aria-label="About Gimbal">
        {info && (
          <span>
            {info.name} {info.version}
          </span>
        )}
      </footer>
      {update && <UpdatePrompt update={update} onClose={() => setUpdate(null)} />}
    </main>
  );
}

export default App;

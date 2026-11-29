import "./App.css";
import { useEffect, useState } from "react";
import { appInfo, type AppInfo } from "./app/api";
import GimbalMark from "./app/GimbalMark";

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);

  useEffect(() => {
    appInfo()
      .then(setInfo)
      // Without the backend's answer the footer stays empty; nothing else depends on it.
      .catch(() => {});
  }, []);

  return (
    <main className="window">
      <section className="welcome">
        <GimbalMark />
        <h1>Gimbal</h1>
        <p className="tagline">Cross-platform workspace and profile manager</p>
        <p className="note">Workspace profiles are coming soon.</p>
      </section>
      <footer className="footer" aria-label="About Gimbal">
        {info && (
          <span>
            {info.name} {info.version}
          </span>
        )}
      </footer>
    </main>
  );
}

export default App;

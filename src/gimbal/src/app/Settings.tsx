import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { BackgroundStatus, ConfigSnapshot } from "../runtime/types";

interface Props {
  snapshot: ConfigSnapshot;
  onReplaced: (snapshot: ConfigSnapshot) => void;
}

/** Start at login, the configuration folder, import, export and Quit. */
export default function Settings({ snapshot, onReplaced }: Props) {
  const [startAtLogin, setStartAtLogin] = useState(false);
  const [background, setBackground] = useState<BackgroundStatus | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    runtime({ kind: "startAtLogin" }).then(setStartAtLogin).catch(() => setStartAtLogin(false));
    runtime({ kind: "background" }).then(setBackground).catch(() => setBackground(null));
  }, []);

  const fail = (e: unknown) => setMessage(String(e));
  const replaced = (next: ConfigSnapshot | null) => {
    if (next) onReplaced(next);
  };

  return (
    <section className="settings" aria-label="Settings">
      <h2>Settings</h2>
      <label className="check">
        <input
          type="checkbox"
          checked={startAtLogin}
          onChange={(e) => runtime({ kind: "setStartAtLogin", enabled: e.target.checked }).then(setStartAtLogin).catch(fail)}
        />
        Start at login
      </label>
      <p className="hint">
        {background?.tray === false
          ? "Closing the window keeps Gimbal running. Open Gimbal again, or use your leader shortcut, to come back."
          : "Closing the window keeps Gimbal running in the tray or menu bar."}
      </p>
      <p>Configuration folder: {snapshot.folder}</p>
      <div className="menu-row">
        <button type="button" onClick={() => runtime({ kind: "chooseFolder" }).then(replaced).catch(fail)}>
          Choose folder…
        </button>
        <button type="button" onClick={() => runtime({ kind: "import", basedOn: snapshot.revision }).then(replaced).catch(fail)}>
          Import…
        </button>
        <button type="button" onClick={() => runtime({ kind: "export" }).then((saved) => saved && setMessage("Exported.")).catch(fail)}>
          Export…
        </button>
        <button type="button" onClick={() => void runtime({ kind: "quit" }).catch(fail)}>
          Quit Gimbal
        </button>
      </div>
      {message && <p role="status">{message}</p>}
    </section>
  );
}

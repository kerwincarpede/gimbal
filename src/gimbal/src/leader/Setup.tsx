import { useState } from "react";
import { leader } from "./api";
import type { LeaderStatus } from "./types";

interface Props {
  status: LeaderStatus;
  shortcut: string | null;
  onChosen: (shortcut: string | null) => void;
}

/** Chooses the root shortcut. Nothing is reserved until the user picks. */
export default function Setup({ status, shortcut, onChosen }: Props) {
  const [error, setError] = useState<string | null>(status.error);

  const choose = (next: string | null) => {
    leader({ kind: "setShortcut", shortcut: next })
      .then(() => {
        setError(null);
        onChosen(next);
      })
      .catch((e: unknown) => setError(String(e)));
  };

  return (
    <section className="setup" aria-label="Leader shortcut">
      <h2>Leader shortcut</h2>
      <p>
        {shortcut
          ? `Press ${shortcut} anywhere to open your leader menu.`
          : "Choose a shortcut that opens your leader menu. Gimbal uses none until you choose."}
      </p>
      {!status.nativeInput && (
        <p className="hint">This system opens menus with a shortcut. Tap and hold triggers are not available here.</p>
      )}
      <div className="menu-row">
        {status.suggestions.map((s) => (
          <button key={s} type="button" aria-pressed={s === shortcut} onClick={() => choose(s)}>
            {s}
          </button>
        ))}
        {shortcut && (
          <button type="button" onClick={() => choose(null)}>
            Turn off
          </button>
        )}
      </div>
      {status.portal.state === "bound" && <p className="hint">Your desktop has this shortcut; you can change it in its keyboard settings.</p>}
      {status.portal.state === "unavailable" && (
        <p className="hint">
          Your desktop did not accept the shortcut ({status.portal.reason}). Add a keyboard shortcut in your desktop settings that runs{" "}
          <code>gimbal --leader</code>.
        </p>
      )}
      {error && <p className="field-problem" role="alert">{error}</p>}
    </section>
  );
}

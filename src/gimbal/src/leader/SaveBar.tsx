import { useEffect } from "react";
import { useToast } from "../app/toast";
import { AUTOSAVE_DELAY_MS, useAutosave, useSaveBlock } from "./useAutosave";
import { useLeaders } from "./useLeaders";

/**
 * Saves Leader Cuts. With Save changes automatically on, each change saves
 * {@link AUTOSAVE_DELAY_MS} after the last edit, waiting while something
 * blocks it, and the status by the map title says how it went. With it off,
 * the bar slides up while there are edits, says what blocks saving, and
 * offers Reload after an outside edit.
 */
export default function SaveBar() {
  const { config, dirty, saving, changedOutside, error, save, discard, reload } = useLeaders();
  const [autosave] = useAutosave();
  const { problem, reason } = useSaveBlock();
  const toast = useToast();
  const blocked = !!reason;

  useEffect(() => {
    if (!autosave || !dirty || saving || blocked) return;
    const timer = setTimeout(() => void save(), AUTOSAVE_DELAY_MS);
    return () => clearTimeout(timer);
    // `config` restarts the wait on every edit.
  }, [autosave, dirty, saving, blocked, config, save]);

  const show = dirty && !autosave;
  const why = reason ?? "Your Leader Cuts changes are not saved yet.";
  return (
    <div className={`savebar${show ? " show" : ""}`} aria-hidden={!show} role="region" aria-label="Unsaved changes">
      <span className={`live${blocked ? " warn" : ""}`} />
      <p>Unsaved changes to Leader Cuts</p>
      <small title={why} role={show && blocked ? "alert" : undefined}>{why}</small>
      {changedOutside ? (
        <button type="button" className="btn signal sm" tabIndex={show ? 0 : -1} onClick={reload}>Reload</button>
      ) : (
        <>
          <button type="button" className="btn ghost sm" tabIndex={show ? 0 : -1} disabled={saving} onClick={discard}>Discard</button>
          <button
            type="button"
            className="btn signal sm"
            tabIndex={show ? 0 : -1}
            disabled={saving || !!problem}
            onClick={() => void save().then((ok) => ok && toast("Leader Cuts saved"))}
          >
            {saving ? "Saving…" : "Save"}
          </button>
        </>
      )}
    </div>
  );
}

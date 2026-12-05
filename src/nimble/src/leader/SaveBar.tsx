import { useEffect } from "react";
import { useToast } from "../app/toast";
import { AUTOSAVE_DELAY_MS, useAutosave, useSaveBlock, useStatusShown } from "./useAutosave";
import { useLeaders } from "./useLeaders";

export default function SaveBar() {
  const { config, dirty, saving, changedOutside, save, discard, reload } = useLeaders();
  const [autosave] = useAutosave();
  const { problem, reason } = useSaveBlock();
  const statusShown = useStatusShown();
  const toast = useToast();
  const blocked = !!reason;

  useEffect(() => {
    if (!autosave || !dirty || saving || blocked) return;
    const timer = setTimeout(() => void save(), AUTOSAVE_DELAY_MS);
    return () => clearTimeout(timer);
  }, [autosave, dirty, saving, blocked, config, save]);

  const show = dirty && (!autosave || (blocked && !statusShown));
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

import { Icon } from "../app/icons";
import { useAutosave, useSaveBlock, useShowsStatus } from "./useAutosave";
import { useLeaders } from "./useLeaders";

/** Under the Save changes automatically switch while autosave is on: Saving…, Saved, or what keeps the changes from saving. */
export default function SaveStatus() {
  const { config, dirty, saving, changedOutside, error, reload } = useLeaders();
  const [autosave] = useAutosave();
  const { reason } = useSaveBlock();
  useShowsStatus();
  if (!autosave || !config) return null;
  // A problem only matters once there is something to save; an outside change or a failed save always shows.
  const blocker = dirty || changedOutside || error ? reason : null;
  return (
    <span className={`save-state${blocker ? " warn" : ""}`} role="status">
      {blocker ? (
        <>
          <Icon name="warn" />
          <span className="save-why">
            Not saved: {blocker}
            {changedOutside && <> <button type="button" className="link-btn" onClick={reload}>Reload</button></>}
          </span>
        </>
      ) : (
        <span className="save-why">{saving || dirty ? "Saving…" : "Saved"}</span>
      )}
    </span>
  );
}

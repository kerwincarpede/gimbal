import FileText from "../app/FileText";
import { Icon } from "../app/icons";
import { useAutosave, useSaveBlock, useShowsStatus } from "./useAutosave";
import { useLeaders } from "./useLeaders";

/** In Leader Cuts while autosave is on: stays quiet unless something keeps changes from saving. */
export default function SaveStatus() {
  const { config, dirty, changedOutside, error, recoveredFrom, reload } = useLeaders();
  const [autosave] = useAutosave();
  const { reason } = useSaveBlock();
  useShowsStatus();
  // A problem only matters once there is something to save; an outside change or a failed save always shows.
  const blocker = dirty || changedOutside || error ? reason : null;
  if (!autosave || !config || !blocker) return null;
  // The last good copy's notice already says where leaders.toml is broken.
  const shown = recoveredFrom && error?.includes("Nimble saves nothing") ? "fix leaders.toml in your editor or with Edit as code first." : blocker;
  return (
    <span className="save-state warn" role="status">
      <Icon name="warn" />
      <span className="save-why">
        Not saved: <FileText text={shown} />
        {changedOutside && <> <button type="button" className="link-btn" onClick={reload}>Reload</button></>}
      </span>
    </span>
  );
}

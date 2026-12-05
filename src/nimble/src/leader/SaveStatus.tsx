import FileText from "../app/FileText";
import { Icon } from "../app/icons";
import { useAutosave, useSaveBlock, useShowsStatus } from "./useAutosave";
import { useLeaders } from "./useLeaders";

export default function SaveStatus() {
  const { config, dirty, changedOutside, error, recoveredFrom, reload } = useLeaders();
  const [autosave] = useAutosave();
  const { reason } = useSaveBlock();
  useShowsStatus();
  const blocker = dirty || changedOutside || error ? reason : null;
  if (!autosave || !config || !blocker) return null;
  const shown = recoveredFrom && error?.includes("Nimble saves nothing") ? "fix leaders.toml in your editor first." : blocker;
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

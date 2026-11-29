import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { useWorkspaces } from "../workspace/useWorkspaces";
import { leadersProblem } from "./triggers";
import { useLeaders } from "./useLeaders";

/**
 * Leader Cuts edits stay explicit-save. The bar slides up while there are
 * edits, says what blocks saving, and offers Reload after an outside edit.
 */
export default function SaveBar() {
  const { platform } = useHost();
  const { profiles } = useWorkspaces();
  const { config, dirty, saving, changedOutside, error, save, discard, reload } = useLeaders();
  const toast = useToast();
  const problem = config ? leadersProblem(config.leaders, platform, profiles) : null;
  const why = changedOutside
    ? "The configuration changed outside Gimbal. Reload to get the latest, then make your changes again."
    : error ?? problem ?? "Your Leader Cuts changes are not saved yet.";
  return (
    <div className={`savebar${dirty ? " show" : ""}`} aria-hidden={!dirty} role="region" aria-label="Unsaved changes">
      <span className={`live${problem || changedOutside || error ? " warn" : ""}`} />
      <p>Unsaved changes to Leader Cuts</p>
      <small title={why} role={dirty && (problem || changedOutside || error) ? "alert" : undefined}>{why}</small>
      {changedOutside ? (
        <button type="button" className="btn signal sm" tabIndex={dirty ? 0 : -1} onClick={reload}>Reload</button>
      ) : (
        <>
          <button type="button" className="btn ghost sm" tabIndex={dirty ? 0 : -1} disabled={saving} onClick={discard}>Discard</button>
          <button
            type="button"
            className="btn signal sm"
            tabIndex={dirty ? 0 : -1}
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

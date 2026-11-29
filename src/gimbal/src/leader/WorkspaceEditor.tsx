import type { Profile } from "../workspace/api";
import type { MenuItem, WorkspaceMode } from "./types";

type WorkspaceItem = Extract<MenuItem, { type: "workspace" }>;

interface Props {
  item: WorkspaceItem;
  /** The saved profiles, or null while they are loading or could not be read. */
  profiles: Profile[] | null;
  onChange: (item: WorkspaceItem) => void;
}

/** Picks the saved workspace profile a leader item starts, and how. */
export default function WorkspaceEditor({ item, profiles, onChange }: Props) {
  const chosen = profiles?.find((profile) => profile.id === item.profileId);
  const removed = profiles !== null && item.profileId !== "" && !chosen;
  const pick = (profileId: string) => {
    const profile = profiles?.find((candidate) => candidate.id === profileId);
    // A label that still names the previous profile follows the new one.
    const previous = chosen?.name ?? "New workspace action";
    const label = !item.label.trim() || item.label === previous ? (profile?.name ?? item.label) : item.label;
    onChange({ ...item, profileId, label });
  };
  return (
    <div className="workspace-action">
      <label className="item-field">
        Workspace profile
        <select value={removed ? "" : item.profileId} onChange={(event) => pick(event.target.value)} disabled={profiles === null}>
          <option value="">Choose a profile</option>
          {profiles?.map((profile) => (
            <option key={profile.id} value={profile.id}>
              {profile.name}
            </option>
          ))}
        </select>
      </label>
      <label className="item-field">
        When chosen
        <select value={item.mode} onChange={(event) => onChange({ ...item, mode: event.target.value as WorkspaceMode })}>
          <option value="activate">Activate the profile</option>
          <option value="restore">Restore its layout only</option>
        </select>
      </label>
      {profiles === null && <p className="hint">Workspace profiles are loading or could not be read.</p>}
      {profiles?.length === 0 && <p className="hint">Create a workspace profile first, then choose it here.</p>}
      {removed && (
        <p className="field-problem" role="alert">
          The profile this action started was removed or replaced by an import. Choose another profile.
        </p>
      )}
      <p className="hint">
        {item.mode === "activate"
          ? "Opens the profile's apps, folders, URLs and trusted commands, then restores its layout. Progress shows in the workspace section."
          : "Moves windows that are already open into the saved layout. Nothing is launched."}
      </p>
    </div>
  );
}

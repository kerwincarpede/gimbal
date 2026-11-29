import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import type { Platform } from "../runtime/types";
import { workspace, type Profile, type WorkspaceConfig, type WorkspaceSnapshot } from "./api";
import ActivationProgress from "./ActivationProgress";
import { useActivation } from "./useActivation";
import ProfileEditor from "./ProfileEditor";
import "./workspace.css";

interface Edit {
  base: WorkspaceSnapshot;
  profile: Profile;
}

/** The profile library and editor in the main window. */
export default function WorkspacePage() {
  const [snapshot, setSnapshot] = useState<WorkspaceSnapshot | null>(null);
  const [platform, setPlatform] = useState<Platform>("macos");
  const [edit, setEdit] = useState<Edit | null>(null);
  const [deleting, setDeleting] = useState<Edit | null>(null);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const activation = useActivation();
  const latestLoad = useRef<Promise<WorkspaceSnapshot | undefined> | undefined>(undefined);

  const reload = useCallback(() => {
    const result: Promise<WorkspaceSnapshot | undefined> = workspace({ kind: "load" }).then(
      (next) => {
        if (latestLoad.current !== result) return latestLoad.current;
        setSnapshot(next);
        setError(null);
        return next;
      },
      (reason: unknown) => {
        if (latestLoad.current !== result) return latestLoad.current;
        setSnapshot(null);
        setError(String(reason));
      },
    );
    latestLoad.current = result;
    return result;
  }, []);

  useEffect(() => {
    let active = true;
    void runtime({ kind: "platform" }).then((next) => {
      if (active) setPlatform(next);
    }).catch(() => {});
    void Promise.resolve().then(() => {
      if (active) void reload();
    });
    const stop = listen(CONFIG_CHANGED_EVENT, () => void reload());
    const focus = () => void reload();
    window.addEventListener("focus", focus);
    return () => {
      active = false;
      latestLoad.current = undefined;
      window.removeEventListener("focus", focus);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload]);

  const persist = async (config: WorkspaceConfig, base: WorkspaceSnapshot, feedback: string) => {
    setSaving(true);
    setMessage(null);
    setError(null);
    try {
      const saved = await workspace({ kind: "save", config, folder: base.folder, basedOn: base.revision });
      const current = await reload();
      if (current?.folder !== saved.folder || current.revision !== saved.revision) {
        setError("The active configuration changed before the save could be confirmed.");
        return;
      }
      setEdit(null);
      setDeleting(null);
      setMessage(feedback);
    } catch (reason) {
      await reload();
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  const base = edit?.base ?? deleting?.base;
  const stale = !!base && (base.revision !== snapshot?.revision || base.folder !== snapshot?.folder);
  const profiles = snapshot?.config.profiles ?? [];
  const saveProfile = () => {
    if (!edit || stale || saving) return;
    const profile = { ...edit.profile, name: edit.profile.name.trim() };
    const previous = edit.base.config.profiles;
    const next = previous.some(({ id }) => id === profile.id)
      ? previous.map((item) => item.id === profile.id ? profile : item)
      : [...previous, profile];
    void persist({ profiles: next }, edit.base, "Profile saved.");
  };

  return (
    <section className="workspace-page" aria-labelledby="workspace-heading">
      <div className="workspace-row workspace-heading">
        <h2 id="workspace-heading">Workspace profiles</h2>
        <button type="button" disabled={!snapshot || !!edit || !!deleting || saving} onClick={() => {
          if (snapshot) setEdit({ base: snapshot, profile: { id: crypto.randomUUID(), name: "", items: [] } });
        }}>New profile</button>
      </div>
      {snapshot && profiles.length === 0 && !edit && <p>No profiles yet.</p>}
      {!snapshot && !error && <p>Loading profiles…</p>}
      {snapshot?.recoveredFrom && <p role="status">Opened workspace profiles from the last good configuration.</p>}
      <ul className="workspace-list">
        {profiles.map((profile) => {
          const profileError = snapshot && Object.prototype.hasOwnProperty.call(snapshot.profileErrors, profile.id)
            ? snapshot.profileErrors[profile.id]
            : null;
          return <li key={profile.id} className="workspace-card workspace-row">
            <div>
              <h3>{profile.name}</h3>
              {profileError && <p className="field-problem">{profileError}</p>}
              {!profile.items.length && <p className="workspace-item-status">No items</p>}
            </div>
            <div className="workspace-row">
              <button type="button" className="cta" aria-label={`Activate ${profile.name}`}
                disabled={!!profileError || !profile.items.length || activation.active || !!edit || !!deleting || saving} onClick={() => {
                  if (snapshot) void activation.activate(profile.id, snapshot);
                }}>Activate</button>
              <button type="button" aria-label={`Edit ${profile.name}`} disabled={!!edit || !!deleting || saving} onClick={() => {
                if (snapshot) setEdit({ base: snapshot, profile });
              }}>Edit</button>
              <button type="button" aria-label={`Delete ${profile.name}`} disabled={!!edit || !!deleting || saving} onClick={() => {
                if (snapshot) setDeleting({ base: snapshot, profile });
              }}>Delete</button>
            </div>
          </li>;
        })}
      </ul>
      {stale && <p role="alert">The configuration changed while you were editing. Cancel and reopen the profile to work from the latest copy.</p>}
      {edit && (
        <ProfileEditor
          profile={edit.profile}
          platform={platform}
          duplicateName={profiles.some(({ id, name }) => id !== edit.profile.id && name.trim().toLowerCase() === edit.profile.name.trim().toLowerCase())}
          saving={saving}
          stale={stale}
          onChange={(profile) => setEdit({ ...edit, profile })}
          onSave={saveProfile}
          onCancel={() => setEdit(null)}
        />
      )}
      {deleting && (
        <div className="workspace-card">
          <p>Delete {deleting.profile.name}?</p>
          <div className="workspace-row">
            <button type="button" disabled={stale || saving} onClick={() => void persist({
              profiles: deleting.base.config.profiles.filter(({ id }) => id !== deleting.profile.id),
            }, deleting.base, "Profile deleted.")}>Delete profile</button>
            <button type="button" disabled={saving} onClick={() => setDeleting(null)}>Keep profile</button>
          </div>
        </div>
      )}
      {activation.activation && <ActivationProgress activation={activation.activation} busy={activation.busy}
        onCancel={() => {
          if (activation.activation) void activation.cancel(activation.activation.id);
        }} />}
      {activation.error && <p role="alert">{activation.error}</p>}
      {message && <p role="status">{message}</p>}
      {error && <div className="workspace-row"><p role="alert">{error}</p><button type="button" onClick={() => void reload()}>Reload profiles</button></div>}
    </section>
  );
}

import { useState } from "react";
import TargetEditor from "../runtime/TargetEditor";
import {
  PLATFORMS,
  PLATFORM_NAMES,
  targetProblem,
  unavailableTargets,
  type Action,
  type Platform,
} from "../runtime/types";
import type { Displays, Profile } from "./api";
import LayoutEditor from "./LayoutEditor";
import { layoutProblem, pruneLayoutsForRemovedItem } from "./layouts";

interface Props {
  profile: Profile;
  platform: Platform;
  displays: Displays | null;
  onRefreshDisplays: () => void;
  duplicateName: boolean;
  saving: boolean;
  stale: boolean;
  onChange: (profile: Profile) => void;
  onSave: () => void;
  onCancel: () => void;
}

/** Edits one profile with the shared per-platform target editor and display layouts. */
export default function ProfileEditor({
  profile,
  platform,
  displays,
  onRefreshDisplays,
  duplicateName,
  saving,
  stale,
  onChange,
  onSave,
  onCancel,
}: Props) {
  const [openItem, setOpenItem] = useState<string | null>(profile.items[0]?.id ?? null);
  const [shownPlatform, setShownPlatform] = useState(platform);
  const replace = (updated: Action) => {
    onChange({ ...profile, items: profile.items.map((item) => (item.id === updated.id ? updated : item)) });
  };
  const addItem = () => {
    const item = { id: crypto.randomUUID(), label: "", targets: unavailableTargets() };
    onChange({ ...profile, items: [...profile.items, item] });
    setOpenItem(item.id);
  };
  const removeItem = (id: string) => {
    onChange({
      ...profile,
      items: profile.items.filter((item) => item.id !== id),
      layouts: pruneLayoutsForRemovedItem(profile.layouts ?? [], id),
    });
  };

  const itemProblem = profile.items
    .map((item, index) => {
      if (!item.label.trim()) return `Enter a name for item ${index + 1}.`;
      for (const targetPlatform of PLATFORMS) {
        const issue = targetProblem(item.targets[targetPlatform], targetPlatform);
        if (issue) return `${item.label} (${PLATFORM_NAMES[targetPlatform]}). ${issue}`;
      }
      return null;
    })
    .find(Boolean);
  const problem = itemProblem ?? layoutProblem(profile);

  return (
    <form
      className="workspace-card"
      aria-label="Profile editor"
      onSubmit={(event) => {
        event.preventDefault();
        onSave();
      }}
    >
      <fieldset disabled={saving} className="workspace-editor">
        <legend>Edit profile</legend>
        <label>
          Profile name
          <input
            required
            value={profile.name}
            onChange={(event) => onChange({ ...profile, name: event.target.value })}
          />
        </label>
        <ol className="workspace-list">
          {profile.items.map((item, index) => (
            <li className="workspace-item" key={item.id}>
              <div className="workspace-row">
                <button
                  type="button"
                  aria-expanded={openItem === item.id}
                  onClick={() => setOpenItem(openItem === item.id ? null : item.id)}
                >
                  {item.label || `Item ${index + 1}`}
                </button>
                <button
                  type="button"
                  aria-label={`Remove ${item.label || `item ${index + 1}`}`}
                  onClick={() => removeItem(item.id)}
                >
                  Remove
                </button>
              </div>
              {openItem === item.id && (
                <div className="workspace-item-fields">
                  <label>
                    Item name
                    <input
                      value={item.label}
                      onChange={(event) => replace({ ...item, label: event.target.value })}
                    />
                  </label>
                  <TargetEditor
                    value={item.targets}
                    onChange={(targets) => replace({ ...item, targets })}
                    platform={shownPlatform}
                    onPlatformChange={setShownPlatform}
                  />
                </div>
              )}
            </li>
          ))}
        </ol>
        <div className="workspace-row">
          <button type="button" onClick={addItem}>
            Add item
          </button>
        </div>

        <LayoutEditor
          profile={profile}
          platform={platform}
          shownPlatform={shownPlatform}
          onPlatformChange={setShownPlatform}
          displays={displays}
          onRefreshDisplays={onRefreshDisplays}
          onChange={onChange}
        />

        {duplicateName && <p className="field-problem">A profile with this name already exists.</p>}
        {problem && <p className="field-problem">{problem}</p>}
        <div className="workspace-row">
          <button
            className="cta"
            type="submit"
            disabled={stale || !profile.name.trim() || duplicateName || !!problem}
          >
            Save profile
          </button>
          <button type="button" onClick={onCancel}>
            Cancel editing
          </button>
        </div>
      </fieldset>
    </form>
  );
}

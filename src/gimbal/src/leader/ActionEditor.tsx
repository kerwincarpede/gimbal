import TargetEditor from "../runtime/TargetEditor";
import type { Platform, PlatformTargets } from "../runtime/types";

interface Props {
  targets: PlatformTargets;
  platform: Platform;
  onPlatformChange: (platform: Platform) => void;
  onChange: (targets: PlatformTargets) => void;
}

/** Adds leader-specific URL guidance to the shared portable target form. */
export default function ActionEditor({ targets, platform, onPlatformChange, onChange }: Props) {
  const target = targets[platform];
  const raycast = target.type === "url" && /^raycast:/i.test(target.url);
  return (
    <>
      <TargetEditor value={targets} platform={platform} onPlatformChange={onPlatformChange} onChange={onChange} />
      {raycast ? (
        <p className="hint">
          Paste the deeplink copied from Raycast, including any encoded arguments. Raycast handles its own confirmation.
        </p>
      ) : (
        <div className="menu-row">
          <button type="button" onClick={() => onChange({ ...targets, [platform]: { type: "url", url: "raycast://" } })}>
            Use Raycast deeplink
          </button>
        </div>
      )}
      {target.type === "unavailable" && <p className="hint">This action is unavailable on the selected platform.</p>}
    </>
  );
}

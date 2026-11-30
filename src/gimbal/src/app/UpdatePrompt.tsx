import { useState } from "react";
import { Icon } from "./icons";
import type { AvailableUpdate } from "./updates";

interface Props {
  update: AvailableUpdate;
  /** The prompt is done: Not now, or a fake update "installed". */
  onClose: () => void;
}

/**
 * Offers the update a check found. Not now closes the prompt; the next
 * launch, or Check now in Settings, asks again.
 */
export default function UpdatePrompt({ update, onClose }: Props) {
  const [installing, setInstalling] = useState(false);
  const [failed, setFailed] = useState(false);

  const install = async () => {
    setInstalling(true);
    setFailed(false);
    try {
      // A real update restarts Gimbal before this resolves.
      await update.install();
      onClose();
    } catch {
      setInstalling(false);
      setFailed(true);
    }
  };

  return (
    <section className="update" role="dialog" aria-labelledby="update-prompt-text">
      <div className="up-row">
        <Icon name="update" />
        <div>
          <b id="update-prompt-text">Gimbal {update.version} is ready. Install and restart?</b>
          <p>Gimbal restarts on the new version. Your leaders and workspaces stay as they are.</p>
        </div>
      </div>
      {failed && (
        <p className="msg bad" role="alert">
          The update could not be installed. Try again later.
        </p>
      )}
      <div className="up-act">
        <button type="button" className="btn ghost sm" onClick={onClose} disabled={installing}>
          Not now
        </button>
        <button type="button" className="btn signal sm" onClick={install} disabled={installing}>
          {installing ? "Installing…" : "Install and restart"}
        </button>
      </div>
    </section>
  );
}

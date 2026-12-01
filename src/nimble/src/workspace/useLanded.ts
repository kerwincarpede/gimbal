import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { ACTIVATION_EVENT, workspace } from "./api";

/**
 * Counts workspace launches and rearranges that finish while the window is
 * open, wherever they started, so the toolbar's mark can land on each one.
 * A run that is cancelled or still going does not count.
 */
export function useLanded(): number {
  const [landed, setLanded] = useState(0);
  useEffect(() => {
    let current = true;
    // The event says only that a run started or ended, so ask which.
    const stop = listen(ACTIVATION_EVENT, () => {
      workspace({ kind: "activation" })
        .then((run) => {
          if (current && run?.state === "finished") setLanded((count) => count + 1);
        })
        .catch(() => {});
    });
    return () => {
      current = false;
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return landed;
}

import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { ACTIVATION_EVENT, workspace } from "./api";

export function useLanded(): number {
  const [landed, setLanded] = useState(0);
  useEffect(() => {
    let current = true;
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

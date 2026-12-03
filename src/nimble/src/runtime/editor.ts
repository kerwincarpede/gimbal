import { useEffect, useState } from "react";
import { runtime } from "./api";

/**
 * Whether VS Code is installed, which Nimble prefers for editing
 * configuration files. False until Nimble has looked, and when it can't tell.
 */
export function useVsCode(): boolean {
  const [installed, setInstalled] = useState(false);
  useEffect(() => {
    let gone = false;
    runtime({ kind: "vscode" })
      .then((found) => {
        if (!gone) setInstalled(found);
      })
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, []);
  return installed;
}

/** Opens a configuration file, such as `tiling` for tiling.toml, in VS Code or else the computer's text editor. */
export function openConfigFile(file: string): Promise<null> {
  return runtime({ kind: "openFile", file });
}

import { useEffect, useState } from "react";
import { runtime } from "./api";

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

export function openConfigFile(file: string): Promise<null> {
  return runtime({ kind: "openFile", file });
}

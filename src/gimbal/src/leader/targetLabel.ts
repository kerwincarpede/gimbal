import type { Target } from "../runtime/types";

const basename = (path: string) => path.trim().replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "";

/** Suggest a label from the local target without exposing command arguments or URL credentials. */
export function targetLabel(target: Target, appName?: string): string {
  switch (target.type) {
    case "app": {
      if (appName?.trim()) return appName.trim();
      if (target.app.kind === "exe") return basename(target.app.path) || "Open app";
      // Keep an unknown identifier intact: Desktop or App alone rarely distinguishes it.
      const id = target.app.id.trim();
      return (target.app.kind === "desktopId" ? id.replace(/\.desktop$/i, "") : id) || "Open app";
    }
    case "folder": return basename(target.path) || "Open folder";
    case "url": {
      try { return new URL(target.url).hostname || "Open website"; }
      catch { return "Open website"; }
    }
    case "urls": {
      const first = targetLabel({ type: "url", url: target.urls[0] ?? "" });
      return first === "Open website" ? "Open websites" : `${first} and ${target.urls.length - 1} more`;
    }
    case "command": {
      const command = target.command;
      if (command.mode === "argv") return basename(command.program) || "Run command";
      // A shell expression isn't a program path. Only name a single literal executable.
      const script = command.script.trim();
      return /^[\w./-]+$/.test(script) ? basename(script) || "Run command" : "Run command";
    }
    case "unavailable": return "Open app";
  }
}

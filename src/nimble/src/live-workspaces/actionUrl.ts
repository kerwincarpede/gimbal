import { validUrl } from "../runtime/types";

/**
 * Why `url` can't be a Workspace URL action, or null. Only web and email links
 * open, so an action can't hand a file or network share to the system.
 * Mirrors `valid_workspace_url` in src-tauri/src/manager/desk_config.rs.
 */
export function actionUrlProblem(url: string): string | null {
  const value = url.trim();
  const ok = validUrl(value) && (/^https?:\/\/[^/]/i.test(value) || /^mailto:./i.test(value));
  return ok ? null : "Enter an http://, https:// or mailto: URL.";
}

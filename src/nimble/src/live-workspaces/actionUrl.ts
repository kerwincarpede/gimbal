import { validUrl } from "../runtime/types";

export function actionUrlProblem(url: string): string | null {
  const value = url.trim();
  const ok = validUrl(value) && (/^https?:\/\/[^/]/i.test(value) || /^mailto:./i.test(value));
  return ok ? null : "Enter an http://, https:// or mailto: URL.";
}

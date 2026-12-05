import { remember, remembered } from "../leader/storage";

export const SETUP_DISMISSED_KEY = "nimble.setupDismissed";

export function setupDismissed(): boolean {
  return remembered(SETUP_DISMISSED_KEY) === "1";
}

export function dismissSetup() {
  remember(SETUP_DISMISSED_KEY, "1");
}

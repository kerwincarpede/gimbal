import { remember, remembered } from "../leader/storage";

/** Where this computer remembers that setup was finished or skipped. */
export const SETUP_DISMISSED_KEY = "nimble.setupDismissed";

/** Whether setup was finished or skipped on this computer, even if the configuration was never saved. */
export function setupDismissed(): boolean {
  return remembered(SETUP_DISMISSED_KEY) === "1";
}

/** Remembers that setup was finished or skipped, so it doesn't open at the next launch. */
export function dismissSetup() {
  remember(SETUP_DISMISSED_KEY, "1");
}

import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach } from "vitest";
import { resetSettings } from "../runtime/settingStore";

afterEach(() => {
  cleanup();
  clearMocks();
});

// Each test starts with every setting at its default.
beforeEach(() => resetSettings());

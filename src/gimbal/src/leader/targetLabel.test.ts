import { expect, it } from "vitest";
import { newShellCommand, type Target } from "../runtime/types";
import { targetLabel } from "./targetLabel";

it.each<[Target, string]>([
  [{ type: "app", app: { kind: "exe", path: "C:\\Apps\\Editor.exe" } }, "Editor.exe"],
  [{ type: "app", app: { kind: "bundleId", id: "com.example.Desktop" } }, "com.example.Desktop"],
  [{ type: "app", app: { kind: "desktopId", id: "org.example.Editor.desktop" } }, "org.example.Editor"],
  [{ type: "app", app: { kind: "aumid", id: "Example!App" } }, "Example!App"],
  [{ type: "app", app: { kind: "exe", path: "" } }, "Open app"],
  [{ type: "app", app: { kind: "bundleId", id: "" } }, "Open app"],
  [{ type: "folder", path: "~/Work/project/" }, "project"],
  [{ type: "urls", urls: ["https://github.com/acme", "https://linear.app"] }, "github.com and 1 more"],
  [{ type: "urls", urls: ["", ""] }, "Open websites"],
  [{ type: "folder", path: "/" }, "Open folder"],
  [{ type: "url", url: "https://user:password@example.org:123/a?secret=1#fragment" }, "example.org"],
  [{ type: "url", url: "mailto:secret@example.org" }, "Open website"],
  [{ type: "url", url: "bad url" }, "Open website"],
  [{ type: "command", command: { ...newShellCommand(), mode: "argv", program: "/usr/bin/git", args: ["secret"], env: [{ name: "KEY", value: "private" }] } }, "git"],
  [{ type: "command", command: newShellCommand("echo $TOKEN | tool") }, "Run command"],
  [{ type: "command", command: newShellCommand("/usr/bin/top") }, "top"],
  [{ type: "unavailable" }, "Open app"],
])("names %j without including private target details", (target, label) => {
  expect(targetLabel(target)).toBe(label);
});

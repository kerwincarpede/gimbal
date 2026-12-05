import type { Channel, InvokeArgs } from "@tauri-apps/api/core";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { AppInfo } from "../app/api";
import type { TextSizeStep } from "../app/textSize";
import type { Theme } from "../app/theme";
import type { InstallProgress, UpdateChannel, UpdateInfo } from "../app/updates";
import type { BarPanelId, BarSettingsRequest, BarSettingsStatus, BarState } from "../bar/api";
import type { AiUsage } from "../bar/ai-usage/api";
import type { DeviceBatteryHealth, DeviceBatterySample, DeviceOutputChoice, DeviceReading } from "../bar/device/api";
import type { SystemReading } from "../bar/system/api";
import type { DropZoneState } from "../dropzone/DropZoneWindow";
import type { HighlightRequest, HighlightResults } from "../focus/api";
import type { LeaderRequest, LeaderResults } from "../leader/api";
import type { LiveWorkspaceRequest, LiveWorkspaceResults } from "../live-workspaces/api";
import type { RuntimeRequest, RuntimeResults } from "../runtime/api";
import type { WorkspaceRequest, WorkspaceResults } from "../workspace/api";

/** A request command's fake: it gets the request and returns that request's result. Request types live in each feature's api.ts. */
type RequestCommand<Req extends { kind: string }, Res extends Record<Req["kind"], unknown>> = (args: {
  request: Req;
}) => Res[Req["kind"]];

/** The Rust commands the page can call, by name, typed by hand from src-tauri/src/. */
type Commands = {
  app_info: () => AppInfo;
  bar_state: () => BarState;
  bar_wing_update: (args: { presentation: number; width?: number }) => null;
  bar_glass_update: (args: { rects: { x: number; y: number; width: number; height: number; radius: number }[] }) => null;
  bar_settings: (args: BarSettingsRequest) => BarSettingsStatus;
  bar_open_workspaces: () => null;
  bar_open_page: () => null;
  bar_close: () => null;
  bar_panel_open: (args: { id: BarPanelId; hover?: boolean }) => null;
  bar_panel_close: () => null;
  bar_panel_fit: (args: { session: number; height: number }) => null;
  bar_release: () => null;
  bar_focus_pass: (args: { forward: boolean }) => boolean;
  system_reading: () => SystemReading;
  open_activity_monitor: () => null;
  ai_usage: () => AiUsage;
  ai_usage_refresh: () => null;
  device_reading: () => DeviceReading;
  set_display_awake: (args: { enabled: boolean }) => null;
  set_volume: (args: { outputId: number; percent: number }) => DeviceReading;
  set_muted: (args: { outputId: number; muted: boolean }) => DeviceReading;
  audio_outputs: () => DeviceOutputChoice[];
  set_audio_output: (args: { outputId: number }) => null;
  battery_health: () => DeviceBatteryHealth | null;
  battery_history: () => DeviceBatterySample[];
  text_scale: () => number;
  set_text_scale: (args: { scale: number }) => number;
  step_text_scale: (args: { step: TextSizeStep }) => number;
  theme: () => Theme;
  set_theme: (args: { theme: Theme }) => Theme;
  fake_update: () => UpdateInfo | null;
  check_update: () => UpdateInfo | null;
  /** `onProgress` is the page's Channel: call its `onmessage` to report progress. */
  install_update: (args: { onProgress: Channel<InstallProgress> }) => null;
  update_channel: () => UpdateChannel;
  set_update_channel: (args: { channel: UpdateChannel }) => null;
  /** `relaunch()` from @tauri-apps/plugin-process. */
  "plugin:process|restart": () => null;
  live_workspace_request: RequestCommand<LiveWorkspaceRequest, LiveWorkspaceResults>;
  runtime_request: RequestCommand<RuntimeRequest, RuntimeResults>;
  leader_request: RequestCommand<LeaderRequest, LeaderResults>;
  workspace_request: RequestCommand<WorkspaceRequest, WorkspaceResults>;
  highlight_request: RequestCommand<HighlightRequest, HighlightResults>;
  dropzone_state: (args: { label: string }) => DropZoneState;
  /** `listen()` from @tauri-apps/api/event. */
  "plugin:event|listen": () => number;
  "plugin:event|unlisten": () => null;
};

/** A Rust command the page can call. */
export type CommandName = keyof Commands;

/** What `command` returns when it succeeds. */
export type CommandResult<C extends CommandName> = Awaited<ReturnType<Commands[C]>>;

/** A fake for each command a test needs. Throw to make the command fail. */
export type CommandHandlers = {
  [C in CommandName]?: (args: Parameters<Commands[C]>[0]) => CommandResult<C> | Promise<CommandResult<C>>;
};

/** One call the page made, in the order it made them. */
export type CommandCall = { cmd: string; payload?: InvokeArgs };

/**
 * Fakes the backend over `mockIPC`, with each handler's result typed from the
 * Rust command of the same name. A command without a handler fails, so a test
 * cannot pass on a backend it never set up. Returns the calls the page made.
 */
export function mockCommands(handlers: CommandHandlers): CommandCall[] {
  const calls: CommandCall[] = [];
  const byName = new Map<string, (args: unknown) => unknown>(
    Object.entries(handlers) as [string, (args: unknown) => unknown][],
  );
  mockIPC((cmd, payload) => {
    calls.push({ cmd, payload });
    const handler = byName.get(cmd);
    if (handler) return handler(payload);
    throw new Error(`No mock for the "${cmd}" command`);
    // Events (`listen`, `emit`) are faked too, so a test can `emit` what Rust would.
  }, { shouldMockEvents: true });
  return calls;
}

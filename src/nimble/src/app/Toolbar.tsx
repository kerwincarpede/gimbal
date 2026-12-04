import { Segmented } from "./controls";
import NimbleLogo from "./NimbleLogo";
import HyperMark from "./HyperMark";
import { Icon } from "./icons";
import { keyLabel, settingsShortcut } from "./keys";
import { useHost } from "./platform";
import { useLeaders } from "../leader/useLeaders";
import { capsLockTapStatusProblem, conflicts, triggerPhrase } from "../leader/triggers";
import { progressPercent } from "./updates";
import { channelName, type Updates } from "./useUpdates";

export type View = "live-workspaces" | "workspaces" | "leaders" | "focus" | "bar";

interface Props {
  view: View;
  onView: (view: View) => void;
  onLeader: (leaderId: string) => void;
  onSettings: () => void;
  updates: Pick<Updates, "version" | "channel" | "available" | "installing" | "openDialog">;
  /** Opens Settings › Updates. */
  onUpdates: () => void;
  /** Counts finished workspace runs; the mark lands again on each one. */
  landed?: number;
}

/** The update on offer, in place of the version: Update available, or how far it has installed. */
function UpdateChip({ updates }: { updates: Props["updates"] }) {
  const { available, installing } = updates;
  if (!available) return null;
  const percent = installing ? progressPercent(installing) : null;
  return (
    <button
      type="button"
      className="tb-update"
      title="Updates"
      aria-label={installing ? `Installing Nimble ${available.info.version}` : `Update available: Nimble ${available.info.version}`}
      onClick={updates.openDialog}
    >
      <Icon name="update" />
      <span>{installing ? (percent === null ? "Installing…" : `Installing ${Math.round(percent)}%`) : "Update available"}</span>
    </button>
  );
}

/** The mark, the app sections, each leader's live key, Settings, and the version and channel (or update chip). */
export default function Toolbar({ view, onView, onLeader, onSettings, updates, onUpdates, landed = 0 }: Props) {
  const { platform, wayland } = useHost();
  const { saved, status } = useLeaders();
  const leaders = saved?.leaders ?? [];
  const clashing = conflicts(leaders);
  const failed = !!status?.error;
  return (
    <header className="toolbar">
      <div className="tb-left">
        <NimbleLogo size={18} enter cue={landed} />
      </div>
      <Segmented<View>
        role="nav"
        label="Sections"
        value={view}
        onChange={onView}
        options={[
          { value: "live-workspaces", label: "Workspaces" },
          { value: "workspaces", label: "Benches" },
          { value: "leaders", label: "Leader Cuts" },
          { value: "focus", label: "Focus" },
          ...(platform === "macos" ? [{ value: "bar" as const, label: "Bar" }] : []),
        ]}
      />
      <div className="tb-right">
        {leaders.length > 0 && (
          <div className="tb-status" role="group" aria-label="Your leaders">
            <span className="tb-label">Leaders</span>
            {leaders.map((leader) => {
              const unbound = !leader.trigger.key;
              const problem = capsLockTapStatusProblem(leader.trigger, platform, wayland, status);
              const warn = clashing.has(leader.id) || failed || !!problem;
              const phrase = triggerPhrase(leader.trigger, platform);
              return (
                <button
                  key={leader.id}
                  type="button"
                  className="tb-lead"
                  title={problem ?? `${leader.name} · ${phrase}`}
                  aria-description={problem ?? undefined}
                  aria-label={`${leader.name} leader, ${phrase}${warn ? ", needs attention" : ""}`}
                  onClick={() => onLeader(leader.id)}
                >
                  <span className={`live${(unbound || problem) ? " off" : warn ? " warn" : ""}`} />
                  <kbd className={`kc xs${leader.trigger.mode === "hyper" ? " hyper-keycap" : ""}`}>{leader.trigger.mode === "hyper" && <HyperMark size={12} />}{unbound ? "—" : keyLabel(leader.trigger.key, platform)}</kbd>
                </button>
              );
            })}
          </div>
        )}
        <button type="button" className="gear" aria-label="Settings" title={`Settings (${settingsShortcut(platform)})`} onClick={onSettings}>
          <Icon name="gear" />
        </button>
        {updates.available ? (
          <UpdateChip updates={updates} />
        ) : (
          updates.version && updates.channel && (
            <button
              type="button"
              className="tb-ver"
              title="Updates"
              aria-label={`Nimble ${updates.version}, ${channelName(updates.channel)} channel`}
              onClick={onUpdates}
            >
              <span className="mono">{updates.version}</span>
              <span className={`chan ${updates.channel}`}>{channelName(updates.channel)}</span>
            </button>
          )
        )}
      </div>
    </header>
  );
}

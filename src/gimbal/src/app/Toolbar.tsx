import { Segmented } from "./controls";
import GimbalMark from "./GimbalMark";
import { Icon } from "./icons";
import { keyLabel, settingsShortcut } from "./keys";
import { useHost } from "./platform";
import { useLeaders } from "../leader/useLeaders";
import { conflicts, triggerPhrase } from "../leader/triggers";

export type View = "workspaces" | "leaders";

interface Props {
  view: View;
  onView: (view: View) => void;
  onLeader: (leaderId: string) => void;
  onSettings: () => void;
}

/** The mark, the two places, each leader's live key, and Settings. */
export default function Toolbar({ view, onView, onLeader, onSettings }: Props) {
  const { platform } = useHost();
  const { saved, status } = useLeaders();
  const leaders = saved?.leaders ?? [];
  const clashing = conflicts(leaders);
  const failed = !!status?.error;
  return (
    <header className="toolbar">
      <div className="tb-left">
        <GimbalMark size={22} />
        <span>Gimbal</span>
      </div>
      <Segmented<View>
        role="nav"
        label="Sections"
        value={view}
        onChange={onView}
        options={[
          { value: "workspaces", label: "Workspaces" },
          { value: "leaders", label: "Leader Cuts" },
        ]}
      />
      <div className="tb-right">
        {leaders.length > 0 && (
          <div className="tb-status" role="group" aria-label="Your leaders">
            <span className="tb-label">Leaders</span>
            {leaders.map((leader) => {
              const unbound = !leader.trigger.key;
              const warn = clashing.has(leader.id) || failed;
              const phrase = triggerPhrase(leader.trigger, platform);
              return (
                <button
                  key={leader.id}
                  type="button"
                  className="tb-lead"
                  title={`${leader.name} · ${phrase}`}
                  aria-label={`${leader.name} leader, ${phrase}${warn ? ", needs attention" : ""}`}
                  onClick={() => onLeader(leader.id)}
                >
                  <span className={`live${unbound ? " off" : warn ? " warn" : ""}`} />
                  <kbd className="kc xs">{unbound ? "—" : keyLabel(leader.trigger.key, platform)}</kbd>
                </button>
              );
            })}
          </div>
        )}
        <button type="button" className="gear" aria-label="Settings" title={`Settings (${settingsShortcut(platform)})`} onClick={onSettings}>
          <Icon name="gear" />
        </button>
      </div>
    </header>
  );
}

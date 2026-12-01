import { useState } from "react";
import Dialog from "../app/Dialog";
import { useHost } from "../app/platform";
import { LeaderSettings } from "./Inspector";
import { triggerProblem } from "./triggers";
import { canonicalLeader, type Leader, type LeaderStatus } from "./types";

interface Props {
  /** "add" for a leader not in the page draft yet, "edit" for one that is. */
  mode: "add" | "edit";
  /** The leader as it opens in the dialogue. */
  leader: Leader;
  /** Every leader in the page draft, for clashes and the only-leader rule. */
  leaders: Leader[];
  status: LeaderStatus | null;
  /** The leader as last saved, if it is saved at all, so Try it opens only what you see. */
  savedLeader: Leader | null;
  /** The control to focus first. */
  focus?: "name" | "key";
  onConfirm: (leader: Leader) => void;
  onRemove: () => void;
  onClose: () => void;
}

const same = (a: Leader, b: Leader | null) => !!b && JSON.stringify(canonicalLeader(a)) === JSON.stringify(canonicalLeader(b));

/**
 * Adding or editing one leader. Changes stay in the dialogue until you
 * confirm them; then they join the page's draft, which autosave or Save keeps.
 */
export default function LeaderDialog({ mode, leader, leaders, status, savedLeader, focus = "name", onConfirm, onRemove, onClose }: Props) {
  const [draft, setDraft] = useState(leader);
  const others = mode === "add" ? [...leaders, draft] : leaders.map((other) => (other.id === draft.id ? draft : other));
  const { platform, wayland } = useHost();
  const named = !!draft.name.trim();
  const keyChanged = mode === "add" || draft.trigger.key !== leader.trigger.key || draft.trigger.mode !== leader.trigger.mode;
  const why = !named ? "Name this leader first." : keyChanged ? triggerProblem(draft.trigger, platform, wayland, status?.hyper) : null;

  return (
    <Dialog
      title={mode === "add" ? "Add leader" : `Edit ${leader.name || "leader"}`}
      eyebrow="Leader Cuts"
      className="ldr-dlg"
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn ghost" onClick={onClose}>Cancel</button>
          <button type="button" className="btn ink" disabled={!!why} title={why ?? undefined} onClick={() => onConfirm(draft)}>
            {mode === "add" ? "Add leader" : "Done"}
          </button>
        </>
      }
    >
      <div className="dlg-body ldr-dlg-body">
        <LeaderSettings
          leader={draft}
          leaders={others}
          status={status}
          saved={same(draft, savedLeader)}
          autoFocus={focus}
          onChange={setDraft}
          onRemove={mode === "edit" ? onRemove : undefined}
        />
      </div>
    </Dialog>
  );
}

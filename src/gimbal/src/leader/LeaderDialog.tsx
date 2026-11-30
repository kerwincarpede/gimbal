import { useState } from "react";
import Dialog from "../app/Dialog";
import { leader as request } from "./api";
import { LeaderSettings } from "./Inspector";
import type { HyperStatus, Leader, LeaderStatus } from "./types";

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

const same = (a: Leader, b: Leader | null) => !!b && JSON.stringify(a) === JSON.stringify(b);

/**
 * Adding or editing one leader. Changes stay in the dialogue until you
 * confirm them; then they join the page's draft, which Save keeps.
 */
export default function LeaderDialog({ mode, leader, leaders, status, savedLeader, focus = "name", onConfirm, onRemove, onClose }: Props) {
  const [draft, setDraft] = useState(leader);
  // Caps Lock as Hyper belongs to this computer, not the configuration, but
  // like the rest of the dialogue it changes nothing until it is confirmed.
  const [reported, setReported] = useState<HyperStatus | undefined>(undefined);
  const hyperStatus = reported ?? status?.hyper;
  const [hyperOn, setHyperOn] = useState<boolean | null>(null);
  const hyperPending = hyperOn ?? !!hyperStatus?.enabled;
  const [hyperError, setHyperError] = useState<string | null>(null);
  const [applying, setApplying] = useState(false);

  const confirm = () => {
    if (!hyperStatus?.supported || hyperPending === hyperStatus.enabled) {
      onConfirm(draft);
      return;
    }
    setApplying(true);
    setHyperError(null);
    request({ kind: "setHyper", enabled: hyperPending })
      .then((next) => {
        setReported(next);
        setHyperOn(null);
        // Stay open to show why Caps Lock could not be remapped.
        if (!next.error) onConfirm(draft);
      })
      .catch((e: unknown) => setHyperError(String(e)))
      .finally(() => setApplying(false));
  };
  const others = mode === "add" ? [...leaders, draft] : leaders.map((other) => (other.id === draft.id ? draft : other));
  const named = !!draft.name.trim();

  return (
    <Dialog
      title={mode === "add" ? "Add leader" : `Edit ${leader.name || "leader"}`}
      eyebrow="Leader Cuts"
      className="ldr-dlg"
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn ghost" onClick={onClose}>Cancel</button>
          <button type="button" className="btn ink" disabled={!named || applying} title={named ? undefined : "Name this leader first."} onClick={confirm}>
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
          hyper={{
            status: hyperStatus,
            enabled: hyperPending,
            error: hyperError,
            onChange: (enabled) => {
              setHyperError(null);
              setHyperOn(enabled);
            },
          }}
        />
      </div>
    </Dialog>
  );
}

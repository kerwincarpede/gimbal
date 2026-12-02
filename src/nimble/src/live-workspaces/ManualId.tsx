import { useId, useState } from "react";
import type { AppRule } from "../workspace/api";
import type { Platform } from "../runtime/types";
import { MANUAL_KINDS, guessField, manualRule, type ManualField } from "./ruleModel";

/** A field to name an app by hand: what kind of ID, and the ID. */
export default function ManualId({ platform, label, onAdd, action }: {
  platform: Platform;
  label: string;
  action: string;
  onAdd: (rule: AppRule) => void;
}) {
  const ids = useId();
  const [text, setText] = useState("");
  const [field, setField] = useState<ManualField | null>(null);
  const kinds = MANUAL_KINDS[platform];
  const chosen = field ?? guessField(text, platform);
  const submit = () => {
    const rule = manualRule(text, chosen);
    if (!rule) return;
    onAdd(rule);
    setText("");
    setField(null);
  };
  return (
    <div className="ar-manual">
      <label className="ws-field">
        <span>{label}</span>
        <input id={`${ids}-text`} className="mono" value={text} autoComplete="off" spellCheck={false}
          placeholder={kinds.find((kind) => kind.field === chosen)?.hint}
          onChange={(event) => setText(event.currentTarget.value)}
          onKeyDown={(event) => { if (event.key === "Enter") { event.preventDefault(); submit(); } }} />
      </label>
      <label className="ws-field">
        <span>Saved as</span>
        <select value={chosen} onChange={(event) => setField(event.currentTarget.value as ManualField)}>
          {kinds.map((kind) => <option key={kind.field} value={kind.field}>{kind.name}</option>)}
        </select>
      </label>
      <button type="button" className="btn" disabled={!text.trim()} onClick={submit}>{action}</button>
    </div>
  );
}


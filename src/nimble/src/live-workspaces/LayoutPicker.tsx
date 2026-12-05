import { useId } from "react";
import type { WorkspaceLayout } from "./api";
import { LAYOUT_CHOICES } from "./tiling";

type Props = {
  label: string;
  disabled?: boolean;
} & ({
  inherited?: undefined;
  value: WorkspaceLayout;
  onChange: (value: WorkspaceLayout) => void;
} | {
  inherited: { title: string; layout: WorkspaceLayout };
  value: WorkspaceLayout | null;
  onChange: (value: WorkspaceLayout | null) => void;
});

export default function LayoutPicker(props: Props) {
  const group = useId();
  const { inherited, value, disabled, label } = props;
  return (
    <fieldset className="ws-choices ws-layout-options" role="radiogroup" aria-label={label} disabled={disabled}>
      {inherited && <label className="ws-choice ws-layout-inherit">
        <input type="radio" name={group} checked={value === null} onChange={() => props.onChange(null)} />
        <strong>{inherited.title} · {inherited.layout === "accordion" ? "Accordion" : "Tiles"}</strong>
      </label>}
      {LAYOUT_CHOICES.map((choice) => <label key={choice.value} className="ws-choice ws-layout-tile">
        <span className={`ws-layout-preview ${choice.value}`} aria-hidden="true"><i /><i /><i /></span>
        <input type="radio" name={group} aria-label={choice.title} aria-describedby={`${group}-${choice.value}`}
          checked={value === choice.value} onChange={() => props.onChange(choice.value)} />
        <strong>{choice.title}</strong><small id={`${group}-${choice.value}`}>{choice.text}</small>
      </label>)}
      <label className="ws-choice ws-layout-tile">
        <span className="ws-layout-preview zones" aria-hidden="true"><i /><i /><i /></span>
        <input type="radio" name={group} disabled checked={false} aria-label="Zones" aria-describedby={`${group}-zones`} />
        <strong>Zones</strong><small id={`${group}-zones`}>Unavailable</small>
      </label>
    </fieldset>
  );
}

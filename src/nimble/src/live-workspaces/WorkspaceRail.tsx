import type { Ref } from "react";
import { Icon, type IconName } from "../app/icons";
import type { NamedWorkspace } from "./api";
import { plateStyle } from "./presentation";
import type { BehaviourPage } from "./selection";

export interface RailEntry {
  page: BehaviourPage | "spacing";
  icon: IconName;
  title: string;
  summary: string;
}

export default function WorkspaceRail({ rows, selected, current, entries, canCreate, onOpen, onSetup, onCreate, navRef }: {
  rows: NamedWorkspace[];
  selected: number;
  current: BehaviourPage | "spacing" | null;
  entries: RailEntry[];
  canCreate: boolean;
  onOpen: (index: number) => void;
  onSetup: (page: BehaviourPage | "spacing") => void;
  onCreate: () => void;
  navRef?: Ref<HTMLElement>;
}) {
  return (
    <nav ref={navRef} className="ws-rail" aria-label="Workspaces and Behaviour">
      <button type="button" className="ws-rail-new" aria-label="New Workspace" title="New Workspace" disabled={!canCreate} onClick={onCreate}><Icon name="plus" /></button>
      <ul className="ws-rail-list">
        {rows.map((row, index) => (
          <li key={row.name}>
            <button type="button" className="ws-plate ws-rail-plate" style={plateStyle(row.color, index)} aria-label={row.name} title={row.name}
              aria-pressed={selected === index} onClick={() => onOpen(index)}>{index + 1}</button>
          </li>
        ))}
      </ul>
      <span className="ws-rail-rule" aria-hidden="true" />
      <ul className="ws-rail-list">
        {entries.map(({ page, icon, title, summary }) => (
          <li key={page}>
            <button type="button" className="icon-btn ws-rail-icon" aria-label={`${title}, ${summary}`} title={`${title} · ${summary}`}
              aria-current={current === page ? "page" : undefined} onClick={() => onSetup(page)}><Icon name={icon} /></button>
          </li>
        ))}
      </ul>
    </nav>
  );
}

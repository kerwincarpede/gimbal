import { useEffect, useId, useState } from "react";
import Dialog from "../app/Dialog";
import { Icon } from "../app/icons";
import { fileManager, useHost } from "../app/platform";
import { AppTile } from "../runtime/TargetFields";
import { workspace, type Displays, type OpenWindows, type Profile } from "./api";
import { Adder } from "./AddItem";
import Arrange, { Canvas } from "./Arrange";
import { healthOf, useHealthChecks } from "./health";
import Items from "./Items";
import { captureItems, pruneLayoutsForRemovedItem } from "./layouts";
import { Glyph } from "./Plate";
import { COLOURS, GLYPHS, addKinds, appsOf, duplicateName, plural, profileProblem, type AddKind } from "./profile";

export type Start = "start" | "capture" | "blank";

interface Props {
  profiles: Profile[];
  displays: Displays | null;
  /** Where to begin: the start screen, or straight into one way of starting. */
  start?: Start;
  onCreate: (profile: Profile) => void;
  onClose: () => void;
}

const STEPS = ["Name", "What opens", "Arrange windows"] as const;

function nextColour(profiles: Profile[]): number {
  for (let colour = 1; colour <= 6; colour += 1) if (!profiles.some((profile) => profile.color === colour)) return colour;
  return 3;
}

/** New workspace: start blank or from what's open now, then Name, What opens and Arrange windows. */
export default function NewWorkspace({ profiles, displays, start = "start", onCreate, onClose }: Props) {
  const { platform } = useHost();
  const ids = useId();
  const [phase, setPhase] = useState<"start" | "capture" | "steps">(start === "blank" ? "steps" : start);
  const [step, setStep] = useState(0);
  const [touched, setTouched] = useState(false);
  const [adding, setAdding] = useState<AddKind | null>(null);
  const [open, setOpen] = useState<OpenWindows | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [profile, setProfile] = useState<Profile>(() => ({ id: crypto.randomUUID(), name: "", items: [], layouts: [], waylandCommand: null, color: nextColour(profiles), glyph: "ring" }));
  const checks = useHealthChecks(profile.items, platform);

  useEffect(() => {
    if (phase !== "start" && phase !== "capture") return;
    let current = true;
    workspace({ kind: "openWindows" })
      .then((next) => {
        if (!current) return;
        setOpen(next);
        setChosen((before) => (before.size ? before : new Set(next.windows.map((window) => window.id))));
      })
      .catch((reason: unknown) => current && setOpen({ available: false, reason: String(reason), displays: [], windows: [] }));
    return () => {
      current = false;
    };
  }, [phase]);

  const name = profile.name.trim();
  const nameProblem = !name ? "Name this workspace to create it." : duplicateName(profiles, name) ? `Another workspace is already called “${name}”.` : null;
  const problems = [
    nameProblem && { step: 0, text: nameProblem },
    !profile.items.length && { step: 1, text: "Add something to open first." },
    profile.items.length > 0 && profileProblem({ ...profile, name: name || "x" }) && { step: 1, text: profileProblem({ ...profile, name: name || "x" }) as string },
  ].filter(Boolean) as { step: number; text: string }[];
  const placements = (profile.layouts ?? []).reduce((total, layout) => total + layout.placements.length, 0);
  const setups = (profile.layouts ?? []).filter((layout) => layout.platform === platform).length;
  const summaries = [
    { text: nameProblem ? (name ? "Name already used" : "Needs a name") : name, ok: !nameProblem },
    { text: profile.items.length ? plural(profile.items.length, "thing") : "Nothing yet", ok: profile.items.length > 0 },
    { text: setups ? `${plural(setups, "setup")} · ${plural(placements, "window")}` : "Optional", ok: null },
  ];

  const create = () => {
    if (problems.length) return;
    onCreate({ ...profile, name });
  };

  const back = () => {
    if (phase === "steps" && step > 0) setStep(step - 1);
    else if (phase === "steps" || phase === "capture") setPhase(start === "blank" ? "start" : phase === "steps" && open?.available && chosen.size && profile.items.length ? "capture" : "start");
  };

  if (phase === "start") {
    const count = open?.windows.length ?? 0;
    return (
      <Dialog title="How do you want to start?" eyebrow="New workspace" onClose={onClose} footer={
        <>
          <span className="why"><Icon name="info" />You can change everything afterwards.</span>
          <button type="button" className="btn ghost" onClick={onClose}>Cancel</button>
        </>
      }>
        <div className="dlg-body enter">
          <div className="starts">
            <button type="button" className="start" data-autofocus onClick={() => setPhase("steps")}>
              <span className="sic"><Icon name="blank" /></span>
              <b>Blank</b>
              <small>Name it, then add what it opens and where windows go.</small>
            </button>
            <button type="button" className="start" onClick={() => setPhase("capture")}>
              <span className="sic"><Icon name="capture" /></span>
              <b>From what's open now</b>
              <small>Keep the apps and window positions you have right now. Nothing to set up by hand.</small>
              <span className="tagrow">
                {open === null ? <span className="tag">Looking…</span> : open.available ? <span className="tag sig">{plural(count, "window")} open</span> : <span className="tag warn">Not available here</span>}
              </span>
            </button>
          </div>
          <p className="start-note">Every start ends in the same three steps, so you can check the name, the list and the windows before you create it.</p>
        </div>
      </Dialog>
    );
  }

  if (phase === "capture") {
    const shown = open?.windows ?? [];
    const preview = open?.available && open.displays.length ? captureItems(open, chosen, platform) : null;
    const apps = new Set(shown.filter((window) => chosen.has(window.id)).map((window) => JSON.stringify(window.app))).size;
    return (
      <Dialog title="Keep what you have open" eyebrow="From what's open now" onClose={onClose} footer={
        <>
          <span className="why" />
          <button type="button" className="btn" onClick={back}><Icon name="back" />Back</button>
          <button type="button" className="btn signal" disabled={!apps} onClick={() => {
            if (!open) return;
            const captured = captureItems(open, chosen, platform);
            setProfile({ ...profile, items: captured.items, layouts: captured.layouts });
            setPhase("steps");
            setStep(0);
          }}>
            Continue with {plural(apps, "thing")}
          </button>
        </>
      }>
        <div className="dlg-body enter">
          {open === null && <p className="faint"><span className="spin" /> Looking at what's open…</p>}
          {open && !open.available && (
            <div className="chip-note warn">
              <Icon name="warn" />
              <span>
                {open.reason ?? "Gimbal can't see the open windows here."}{" "}
                <button type="button" className="link-btn" onClick={() => setPhase("steps")}>Start blank</button>
              </span>
            </div>
          )}
          {open?.available && (
            <>
              <p className="sub" style={{ margin: 0 }}>Tick what this workspace should open. Gimbal saves where each window is, for the displays you have now.</p>
              <div className="cap-grid">
                <ul className="cap-list" aria-label="Open now">
                  {!shown.length && <li className="faint">No windows are open.</li>}
                  {shown.map((window) => {
                    const on = chosen.has(window.id);
                    const display = open.displays.find(({ id }) => id === window.displayId)?.name;
                    return (
                      <li key={window.id}>
                        <button type="button" className="cap-row" role="checkbox" aria-checked={on} onClick={() => setChosen((before) => {
                          const next = new Set(before);
                          if (!next.delete(window.id)) next.add(window.id);
                          return next;
                        })}>
                          <span className="cbx"><Icon name="check" /></span>
                          <AppTile name={window.appName} size={26} />
                          <span style={{ minWidth: 0 }}>
                            <b>{window.appName}</b>
                            <small>{[window.title, display].filter(Boolean).join(" · ")}</small>
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
                {preview && preview.layouts[0] && (
                  <Canvas profile={{ ...profile, items: preview.items }} layout={preview.layouts[0]} live={{ platform, displays: open.displays, wayland: false, unavailable: null }} platform={platform} mini />
                )}
              </div>
            </>
          )}
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog
      title={name || "Untitled workspace"}
      eyebrow="New workspace"
      onClose={onClose}
      below={
        <nav className="steptabs" aria-label="Steps">
          {STEPS.map((label, index) => (
            <button key={label} type="button" className={`stab${summaries[index].ok ? " done" : ""}`} aria-current={index === step ? "step" : undefined} onClick={() => setStep(index)}>
              <span className="n">{index + 1}</span>
              <b>{label}</b>
              <small className={summaries[index].ok === true ? "ok" : summaries[index].ok === false && (index !== 0 || touched) ? "bad" : ""}>{summaries[index].text}</small>
            </button>
          ))}
        </nav>
      }
      footer={
        <>
          <span className="why" role="status">
            {problems.length ? <><Icon name="info" />{problems[0].text}</> : <><Icon name="check" />Ready to create</>}
          </span>
          {(step > 0 || start !== "blank") && <button type="button" className="btn" onClick={back}><Icon name="back" />Back</button>}
          {step < 2 && <button type="button" className="btn" onClick={() => setStep(step + 1)}>Next<Icon name="chev" /></button>}
          <button type="button" className="btn signal" disabled={problems.length > 0} title={problems[0]?.text} onClick={create}>Create workspace</button>
        </>
      }
    >
      <div className="dlg-body enter" key={step}>
        {step === 0 && (
          <>
            <div>
              <h3>Name your workspace</h3>
              <p className="sub">Use the name you'd say out loud. It shows in the list and in Leader Cuts.</p>
            </div>
            <div className="field">
              <label htmlFor={`${ids}-name`}>Name</label>
              <input
                id={`${ids}-name`}
                type="text"
                value={profile.name}
                placeholder="Client work"
                maxLength={60}
                autoComplete="off"
                autoFocus
                data-autofocus
                aria-invalid={touched && !!nameProblem}
                onChange={(e) => {
                  setTouched(true);
                  setProfile({ ...profile, name: e.target.value });
                }}
                onKeyDown={(e) => e.key === "Enter" && setStep(1)}
              />
              {touched && nameProblem && <p className="msg bad" role="alert"><Icon name="warn" />{nameProblem}</p>}
            </div>
            <div className="field">
              <span className="label" id={`${ids}-colour`}>Colour</span>
              <div className="swatches" role="radiogroup" aria-labelledby={`${ids}-colour`}>
                {COLOURS.map((colour, index) => (
                  <button key={colour} type="button" className={`swatch c${index + 1}`} role="radio" aria-checked={profile.color === index + 1} aria-label={colour} onClick={() => setProfile({ ...profile, color: index + 1 })} />
                ))}
              </div>
            </div>
            <div className="field">
              <span className="label" id={`${ids}-mark`}>Mark</span>
              <div className="glyphs" role="radiogroup" aria-labelledby={`${ids}-mark`}>
                {GLYPHS.map(({ shape, name: label }) => (
                  <button key={shape} type="button" className="glyph-btn" role="radio" aria-checked={(profile.glyph ?? "ring") === shape} aria-label={label} onClick={() => setProfile({ ...profile, glyph: shape })}>
                    <Glyph shape={shape} />
                  </button>
                ))}
              </div>
            </div>
          </>
        )}
        {step === 1 && (
          <>
            <div>
              <h3>What should open?</h3>
              <p className="sub">Things open in this order; drag a handle to change it. You're setting up this computer. Other computers are optional.</p>
            </div>
            <div className="types">
              {addKinds(fileManager(platform)).map(({ kind, label, text, icon }) => (
                <button key={kind} type="button" className="type" aria-pressed={adding === kind} onClick={() => setAdding(adding === kind ? null : kind)}>
                  <Icon name={icon} />
                  <b>{label}</b>
                  <small>{text}</small>
                </button>
              ))}
            </div>
            {adding && (
              <Adder
                kind={adding}
                taken={appsOf(profile.items, platform)}
                onClose={() => setAdding(null)}
                onAdd={(item) => {
                  setProfile({ ...profile, items: [...profile.items, item] });
                  setAdding(null);
                }}
              />
            )}
            <Items
              items={profile.items}
              empty="Nothing here yet. Choose App, Folder, Website or Command above to add the first thing."
              health={(item) => healthOf(item, platform, checks.installed, checks.trusted)}
              onChange={(items) => setProfile({ ...profile, items })}
              onRemove={(item) => setProfile({ ...profile, items: profile.items.filter(({ id }) => id !== item.id), layouts: pruneLayoutsForRemovedItem(profile.layouts ?? [], item.id) })}
            />
          </>
        )}
        {step === 2 && <Arrange profile={profile} displays={displays} onChange={setProfile} />}
      </div>
    </Dialog>
  );
}

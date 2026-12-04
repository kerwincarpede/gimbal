import { Fragment, useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { menus, type AppRequest, type MenuEntry, type MenuTitle } from "./api";
import { menuItems } from "./menuKeys";
import "./app-menus.css";

/** The menus read so far, by the path of the item that opens each: a menu bar index, then item indexes. */
type Loaded = Record<string, MenuEntry[] | "failed">;

const key = (path: number[]) => path.join(".");
const isWithin = (value: string, parent: string) => value === parent || value.startsWith(`${parent}.`);

/**
 * The app's own menus as chips, with the open menu and its submenus drawn below. Menus are read through Accessibility
 * only when they open, and choosing an item presses it in the app.
 */
export function AppMenus({ pid, onRun }: { pid: number; onRun: (request: AppRequest) => void }) {
  const [titles, setTitles] = useState<MenuTitle[]>([]);
  const [open, setOpen] = useState<number | null>(null);
  const [loaded, setLoaded] = useState<Loaded>({});
  const root = useRef<HTMLDivElement>(null);
  // The menu to put the keyboard in once it has been read.
  const focusWhenLoaded = useRef<string | null>(null);
  // Changes whenever the open menu does, so a late answer for an old one is dropped.
  const generation = useRef(0);

  useEffect(() => {
    let disposed = false;
    // The menus are a nicety: Hide, Quit and the windows work without them.
    menus({ kind: "menuBar", pid }).then((value) => { if (!disposed) setTitles(value); }).catch(() => {});
    return () => { disposed = true; };
  }, [pid]);

  const read = (path: number[]) => {
    const current = generation.current;
    menus({ kind: "menuItems", pid, path })
      .catch((): "failed" => "failed")
      .then((value) => { if (generation.current === current) setLoaded((all) => ({ ...all, [key(path)]: value })); });
  };

  // Puts focus on the first item of the menu the keyboard asked for, as soon as it is read.
  useEffect(() => {
    const wanted = focusWhenLoaded.current;
    if (wanted === null || !loaded[wanted]) return;
    focusWhenLoaded.current = null;
    menuItems(root.current?.querySelector<HTMLElement>(`[data-menu="${wanted}"]`) ?? null)[0]?.focus();
  }, [loaded]);

  const chip = (index: number) => root.current?.querySelector<HTMLElement>(`[data-chip="${index}"]`);
  const openMenu = (index: number, focusItems: boolean) => {
    generation.current += 1;
    setOpen(index);
    setLoaded({});
    focusWhenLoaded.current = focusItems ? String(index) : null;
    read([index]);
  };
  const closeMenu = () => {
    generation.current += 1;
    focusWhenLoaded.current = null;
    setOpen(null);
    setLoaded({});
  };
  const expand = (path: number[]) => {
    focusWhenLoaded.current = key(path);
    read(path);
  };
  const collapse = (path: number[]) => {
    const parent = key(path);
    setLoaded((all) => Object.fromEntries(Object.entries(all).filter(([name]) => !isWithin(name, parent))));
    root.current?.querySelector<HTMLElement>(`[data-path="${parent}"]`)?.focus();
  };

  const onChipClick = (index: number, event: MouseEvent) => {
    if (open === index) closeMenu();
    // A key press on a chip clicks it, and then the keyboard goes into the menu.
    else openMenu(index, event.detail === 0);
  };
  const onChipKey = (index: number, event: KeyboardEvent) => {
    const at = titles.findIndex((title) => title.index === index);
    const sideways = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (sideways) {
      const next = titles[(at + sideways + titles.length) % titles.length];
      chip(next.index)?.focus();
      if (open !== null) openMenu(next.index, false);
    } else if (event.key === "ArrowDown") {
      if (open === index && loaded[String(index)]) menuItems(root.current?.querySelector<HTMLElement>(`[data-menu="${index}"]`) ?? null)[0]?.focus();
      else openMenu(index, true);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const onItemKey = (event: KeyboardEvent) => {
    const target = (event.target as HTMLElement).closest<HTMLElement>("[data-path]");
    if (!target || (event.key !== "ArrowRight" && event.key !== "ArrowLeft")) return;
    const path = target.dataset.path!.split(".").map(Number);
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "ArrowRight" && target.dataset.submenu) {
      if (!loaded[key(path)]) expand(path);
      else menuItems(root.current?.querySelector<HTMLElement>(`[data-menu="${key(path)}"]`) ?? null)[0]?.focus();
    } else if (path.length > 2 && event.key === "ArrowLeft") {
      collapse(path.slice(0, -1));
    } else if (open !== null && path.length === 2) {
      // On the top level of a menu, the sideways arrows go to the neighbouring menu, as in the menu bar.
      const at = titles.findIndex((title) => title.index === open);
      const next = titles[(at + (event.key === "ArrowRight" ? 1 : -1) + titles.length) % titles.length];
      chip(next.index)?.focus();
      openMenu(next.index, true);
    }
  };

  if (titles.length === 0) return null;

  const levels = (path: number[]) => {
    const entries = loaded[key(path)];
    if (!entries) return null;
    if (entries === "failed") return <div className="bar-appmenu-note" role="note">Could not read this menu.</div>;
    return entries.map((entry) => {
      if (entry.separator) return <div key={entry.index} role="separator" className="bar-appmenu-separator" />;
      const own = [...path, entry.index];
      const expanded = entry.submenu && Boolean(loaded[key(own)]);
      const press = () => {
        if (entry.submenu) {
          if (expanded) collapse(own);
          else expand(own);
        } else onRun({ kind: "pressMenuItem", pid, path: own, title: entry.title });
      };
      return (
        <Fragment key={entry.index}>
          <button type="button" className="bar-appmenu-item" disabled={!entry.enabled}
            role={entry.mark ? "menuitemcheckbox" : "menuitem"}
            aria-checked={entry.mark ? (entry.mark === "mixed" ? "mixed" : true) : undefined}
            aria-haspopup={entry.submenu ? "menu" : undefined} aria-expanded={entry.submenu ? expanded : undefined}
            data-path={key(own)} data-submenu={entry.submenu || undefined} onClick={press}>
            <span className="bar-appmenu-mark" aria-hidden="true">{entry.mark === "check" ? "✓" : entry.mark === "mixed" ? "–" : ""}</span>
            <span className="bar-appmenu-title">{entry.title}</span>
            <span className="bar-appmenu-hint" aria-hidden="true">{entry.submenu ? "›" : entry.shortcut}</span>
          </button>
          {expanded && (
            <div role="menu" aria-label={entry.title} className="bar-appmenu-sub" data-menu={key(own)}>{levels(own)}</div>
          )}
        </Fragment>
      );
    });
  };

  const openTitle = titles.find((title) => title.index === open);
  return (
    <div ref={root} className="bar-appmenus">
      <div role="menubar" aria-label="App menus" className="bar-appmenu-bar">
        {titles.map(({ index, title }, position) => (
          <button key={index} type="button" role="menuitem" className="bar-appmenu-chip" data-chip={index}
            data-first={position === 0 || undefined} aria-haspopup="menu" aria-expanded={open === index}
            onClick={(event) => onChipClick(index, event)} onKeyDown={(event) => onChipKey(index, event)}>
            {title}
          </button>
        ))}
      </div>
      {openTitle && (
        <div role="menu" aria-label={openTitle.title} className="bar-appmenu-list" data-menu={String(openTitle.index)} onKeyDown={onItemKey}>
          {levels([openTitle.index])}
        </div>
      )}
    </div>
  );
}

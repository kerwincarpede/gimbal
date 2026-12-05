// Small behaviour for the Customise study's mockups. Fixtures only: nothing
// is saved and nothing leaves the page.
(() => {
  const set = (el, on) => el.setAttribute("aria-checked", String(on));
  document.addEventListener("click", (event) => {
    const t = event.target;
    // Tabs: a button with data-tab shows the panel with the same name in its group.
    const tab = t.closest("[data-tab]");
    if (tab) {
      const group = tab.closest("[data-tabs]");
      tab.parentElement.querySelectorAll("[data-tab]").forEach((b) => set(b, b === tab));
      if (group) {
        group.querySelectorAll("[data-panel]").forEach((p) => { if (p.closest("[data-tabs]") === group) p.hidden = p.dataset.panel !== tab.dataset.tab; });
        group.querySelectorAll("[data-sig]").forEach((p) => { if (tab.parentElement.hasAttribute("data-sigs")) p.dataset.sig = tab.dataset.tab; });
      }
      return;
    }
    // The narrow window: a row opens its inspector; Back returns to the list.
    const go = t.closest("[data-go]");
    if (go && go.closest("[data-live]")) {
      event.preventDefault();
      const body = go.closest("[data-live]").querySelector(".body3");
      body.dataset.view = "detail";
      body.querySelectorAll(".insp > [data-detail]").forEach((d) => { d.hidden = d.dataset.detail !== go.dataset.go; });
      body.querySelectorAll("[data-go]").forEach((r) => r.classList.toggle("sel", r.dataset.go === go.dataset.go));
      body.querySelector(`.insp > [data-detail="${go.dataset.go}"] .compact-back`)?.focus();
      return;
    }
    const back = t.closest("[data-back]");
    if (back) {
      const body = back.closest(".body3");
      body.dataset.view = "list";
      body.querySelector("[data-go].sel")?.focus();
      return;
    }
    const width = t.closest("[data-width]");
    if (width) { document.querySelector(".liveframe").style.width = `${width.dataset.width}px`; return; }
    // Switches and single choices answer the click.
    const sw = t.closest("button.sw");
    if (sw && !sw.disabled) { set(sw, sw.getAttribute("aria-checked") !== "true"); return; }
    const radio = t.closest('[role="radio"]');
    if (radio && !radio.matches("a[href]") && !radio.disabled) {
      const group = radio.closest('[role="radiogroup"], .seg, .choices, .pcards, .fgrid, .ptiles');
      group?.querySelectorAll('[role="radio"]').forEach((r) => set(r, r === radio));
    }
  });
  // Esc closes an open dialog, as the app's dialogs do.
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    const close = document.querySelector(".scrim [data-close]");
    if (close) location.href = close.getAttribute("href");
    const body = document.querySelector('[data-live] .body3[data-view="detail"]');
    if (body) body.querySelector(".insp > :not([hidden]) [data-back]")?.click();
  });
})();

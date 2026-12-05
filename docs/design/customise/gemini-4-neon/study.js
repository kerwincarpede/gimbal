/* Zero-dependency fixture script for the Nimble desktop customisation study.
   Powers tabs, accordions, live Focus/Bar previews, bar widget highlighting,
   first-run live map progression, and workspace selection. */
(function () {
  "use strict";

  // 1. Tab / panel groups
  document.querySelectorAll("[data-tabs]").forEach(function (group) {
    var gid = group.getAttribute("data-tabs");
    var btns = Array.from(group.querySelectorAll("[data-tab]"));
    function activate(val) {
      btns.forEach(function (b) {
        var on = b.getAttribute("data-tab") === val;
        b.setAttribute("aria-selected", on ? "true" : "false");
        b.setAttribute("aria-pressed", on ? "true" : "false");
      });
      document.querySelectorAll('[data-panel^="' + gid + ':"]').forEach(function (p) {
        var pval = p.getAttribute("data-panel").slice(gid.length + 1);
        p.hidden = pval !== val;
      });
    }
    btns.forEach(function (b) {
      b.addEventListener("click", function () {
        activate(b.getAttribute("data-tab"));
      });
    });
  });

  // 2. Synced Workspace selection (does not switch live windows)
  document.querySelectorAll("[data-ws-pick]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var ws = btn.getAttribute("data-ws-pick");
      document.querySelectorAll("[data-ws-pick]").forEach(function (other) {
        var match = other.getAttribute("data-ws-pick") === ws;
        other.classList.toggle("sel", match);
        other.setAttribute("aria-current", match ? "true" : "false");
      });
      document.querySelectorAll("[data-ws-detail]").forEach(function (panel) {
        panel.hidden = panel.getAttribute("data-ws-detail") !== ws;
      });
      document.querySelectorAll("[data-key-ws]").forEach(function (k) {
        k.classList.toggle("sel", k.getAttribute("data-key-ws") === ws);
      });
    });
  });

  // 3. Accordions
  document.querySelectorAll(".acc-btn").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var item = btn.closest(".acc-item");
      if (!item) return;
      var open = item.getAttribute("data-open") === "true";
      item.setAttribute("data-open", open ? "false" : "true");
      btn.setAttribute("aria-expanded", open ? "false" : "true");
      var body = item.querySelector(".acc-body");
      if (body) body.hidden = open;
    });
  });

  // 4. Switches
  document.querySelectorAll("button.sw:not(:disabled)").forEach(function (sw) {
    sw.addEventListener("click", function () {
      var on = sw.getAttribute("aria-checked") === "true";
      sw.setAttribute("aria-checked", on ? "false" : "true");
    });
  });

  // 5. Radio groups
  document.querySelectorAll('[role="radiogroup"]').forEach(function (rg) {
    var items = Array.from(rg.querySelectorAll('[role="radio"]'));
    items.forEach(function (item) {
      item.addEventListener("click", function () {
        items.forEach(function (other) {
          other.setAttribute("aria-checked", other === item ? "true" : "false");
        });
      });
    });
  });

  // 6. Range outputs
  document.querySelectorAll('input[type="range"]').forEach(function (input) {
    var out = input.parentElement && input.parentElement.querySelector("output");
    if (!out) return;
    var unit = input.getAttribute("data-unit") || "";
    input.addEventListener("input", function () {
      out.textContent = input.value + unit;
    });
  });

  // 7. Focus live preview & signal simulator
  var focusWin = document.getElementById("focus-live-win");
  var focusDim = document.getElementById("focus-live-dim");
  var focusName = document.getElementById("focus-live-name");
  var focusHint = document.getElementById("focus-live-hint");
  var mapFocus = document.getElementById("map-focus-win");
  if (focusWin) {
    var PRESETS = {
      frame: { cls: "mark-frame", map: "mini-win focused-ring", dim: 0, name: "Frame", hint: "A thin line around the window." },
      aura: { cls: "mark-aura", map: "mini-win focused-ring", dim: 0, name: "Aura", hint: "A soft glow that spills past the edge." },
      spotlight: { cls: "mark-spotlight", map: "mini-win focused-ring", dim: 35, name: "Spotlight", hint: "A hairline, with every other window dimmed." },
      corners: { cls: "mark-corners", map: "mini-win focused-ring c1-ring", dim: 0, name: "Corners", hint: "Brackets at the corners, in the Workspace colour." },
      tag: { cls: "mark-tag", map: "mini-win focused-ring c1-ring", dim: 0, name: "Tag", hint: "A thin line with a tab in the Workspace colour." },
      flash: { cls: "mark-flash", map: "mini-win focused-ring", dim: 0, name: "Flash", hint: "A bold frame that pulses when focus moves." },
      custom: { cls: "mark-aura", map: "mini-win focused-ring", dim: 18, name: "Custom", hint: "Your own changes. Save them to keep them as a preset." }
    };
    var current = PRESETS.frame;
    document.querySelectorAll("[data-focus-preset]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var meta = PRESETS[btn.getAttribute("data-focus-preset")];
        if (!meta) return;
        current = meta;
        focusWin.className = "fc-win-main " + meta.cls;
        if (mapFocus) mapFocus.className = meta.map;
        if (focusDim) focusDim.style.background = "rgb(0 0 0 / " + meta.dim + "%)";
        if (focusName) focusName.textContent = meta.name;
        if (focusHint) focusHint.textContent = meta.hint;
      });
    });
    document.querySelectorAll("[data-focus-signal]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var sig = btn.getAttribute("data-focus-signal");
        document.querySelectorAll("[data-focus-signal]").forEach(function (o) {
          o.setAttribute("aria-pressed", o === btn ? "true" : "false");
        });
        focusWin.className = "fc-win-main " + (sig === "normal" ? current.cls : "sig-" + sig);
        if (mapFocus) {
          mapFocus.className = "mini-win focused-ring" + (sig === "leader" ? " amber" : sig === "paused" ? " paused" : sig === "desk" ? " c1-ring" : "");
        }
      });
    });
  }

  // 8. Bar preview widget click highlights its matching widget row beside it
  var barStage = document.getElementById("bar-live-stage");
  if (barStage) {
    barStage.querySelectorAll("[data-bar-widget]").forEach(function (item) {
      item.addEventListener("click", function () {
        var w = item.getAttribute("data-bar-widget");
        barStage.querySelectorAll("[data-bar-widget]").forEach(function (o) {
          o.classList.toggle("sel", o.getAttribute("data-bar-widget") === w);
        });
        document.querySelectorAll("[data-widget-row]").forEach(function (row) {
          row.classList.toggle("hi", row.getAttribute("data-widget-row") === w);
        });
        var hint = document.getElementById("bar-selection-hint");
        if (hint) hint.textContent = "Inspecting widget: " + w;
      });
    });
    document.querySelectorAll("[data-bar-theme]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        barStage.classList.toggle("black-theme", btn.getAttribute("data-bar-theme") === "black");
        document.querySelectorAll("[data-bar-theme]").forEach(function (o) {
          o.setAttribute("aria-pressed", o === btn ? "true" : "false");
        });
      });
    });
    document.querySelectorAll("[data-bar-marker]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var m = btn.getAttribute("data-bar-marker");
        document.querySelectorAll("[data-bar-marker]").forEach(function (o) {
          o.setAttribute("aria-pressed", o === btn ? "true" : "false");
        });
        barStage.querySelectorAll(".bar-item.ws-cur").forEach(function (slot) {
          slot.classList.remove("ring", "bar-mark", "dot-mark");
          if (m === "ring") slot.classList.add("ring");
          if (m === "bar") slot.classList.add("bar-mark");
          if (m === "dot") slot.classList.add("dot-mark");
        });
      });
    });
  }

  // 9. First-run live checklist: each step visibly updates the displays on the map!
  var obSteps = Array.from(document.querySelectorAll("[data-ob-step]"));
  if (obSteps.length) {
    function setObStep(step) {
      obSteps.forEach(function (btn) {
        var n = Number(btn.getAttribute("data-ob-step"));
        btn.classList.toggle("cur", n === step);
        btn.classList.toggle("done", n < step);
      });
      document.querySelectorAll("[data-ob-panel]").forEach(function (p) {
        p.hidden = Number(p.getAttribute("data-ob-panel")) !== step;
      });
      // Update live map preview progressively
      document.querySelectorAll("[data-ob-show-from]").forEach(function (el) {
        var minStep = Number(el.getAttribute("data-ob-show-from"));
        el.hidden = step < minStep;
      });
      var emptyMsg = document.getElementById("ob-empty-map-note");
      if (emptyMsg) emptyMsg.hidden = step >= 1;
      var focusWinEl = document.getElementById("ob-map-focus");
      if (focusWinEl) focusWinEl.classList.toggle("focused-ring", step >= 5);
      var countEl = document.getElementById("ob-setup-chip");
      if (countEl) countEl.textContent = "Setup " + Math.max(0, step - 1) + " of 5";
    }
    obSteps.forEach(function (btn) {
      btn.addEventListener("click", function () {
        setObStep(Number(btn.getAttribute("data-ob-step")));
      });
    });
    document.querySelectorAll("[data-ob-goto]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        setObStep(Number(btn.getAttribute("data-ob-goto")));
      });
    });
  }
})();

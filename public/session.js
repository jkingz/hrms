// Unsaved-changes guard and session-timeout warning for signed-in pages (#125, design-system §13).
// Plain script, no WebAssembly: it has to work when the app hasn't hydrated.
(() => {
  const WARN = 120; // seconds before the session ends that we warn
  const EVERY = 30000; // ms between asks
  const KEY = "draft:";
  // shortcut: a name list, not a data model; drafts hold plain text fields only, and never pay or ID values.
  const SENSITIVE = /bank|iban|account|routing|tax|ssn|national|passport|salary|pay|ident|secret|token|otp/i;
  const TEXT = /^(text|date|number|email|tel|search|url)$/;

  const dirty = new Set();
  const live = () => {
    for (const f of dirty) if (!f.isConnected) dirty.delete(f);
    return dirty.size > 0;
  };
  const tracked = (e) => {
    const f = e.target.form;
    return f && f.method !== "get" ? f : null;
  };
  document.addEventListener("input", (e) => {
    const f = tracked(e);
    if (f) dirty.add(f);
  });
  document.addEventListener("submit", (e) => dirty.delete(e.target));
  document.addEventListener("reset", (e) => dirty.delete(e.target));
  window.addEventListener("beforeunload", (e) => {
    if (live()) {
      e.preventDefault();
      e.returnValue = "";
    }
  });
  // in-app links don't fire beforeunload; shortcut: window.confirm and not the Back button, a dialog later.
  document.addEventListener(
    "click",
    (e) => {
      const a = e.target.closest && e.target.closest("a[href]");
      if (!a || !live() || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey) return;
      if (a.target === "_blank" || a.origin !== location.origin || a.hasAttribute("download")) return;
      if (confirm("You have changes that aren't saved. Leave this page?")) dirty.clear();
      else {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true,
  );

  // drafts: kept in this tab only, for 12 hours, so they survive signing back in
  const saveDrafts = () => {
    const forms = {};
    [...document.forms].forEach((f, i) => {
      if (!dirty.has(f) || f.querySelector("input[type=password]")) return;
      const fields = {};
      for (const el of f.elements) {
        const ok = el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && TEXT.test(el.type));
        if (ok && el.name && el.value && !SENSITIVE.test(el.name)) fields[el.name] = el.value;
      }
      if (Object.keys(fields).length) forms[i] = fields;
    });
    if (Object.keys(forms).length) sessionStorage.setItem(KEY + location.pathname, JSON.stringify({ at: Date.now(), forms }));
  };
  const restoreDrafts = (tries = 20) => {
    const raw = sessionStorage.getItem(KEY + location.pathname);
    if (!raw) return;
    const { at, forms } = JSON.parse(raw);
    if (Date.now() - at > 12 * 3600 * 1000) return sessionStorage.removeItem(KEY + location.pathname);
    let left = 0;
    for (const [i, fields] of Object.entries(forms)) {
      const f = document.forms[i];
      if (!f) { left++; continue; }
      for (const [name, value] of Object.entries(fields)) {
        const el = f.elements[name];
        if (el && el.value === el.defaultValue) {
          el.value = value;
          el.dispatchEvent(new Event("input", { bubbles: true }));
        }
      }
    }
    // the page streams in; try again until its forms exist
    if (left && tries) setTimeout(() => restoreDrafts(tries - 1), 500);
    else sessionStorage.removeItem(KEY + location.pathname);
  };
  restoreDrafts();
  let path = location.pathname;
  setInterval(() => {
    if (path !== location.pathname) restoreDrafts((path = location.pathname) && 20);
  }, 1000);

  // session
  let seen = false; // a 401 before we've seen a session is just a signed-out page
  let deadline = 0;
  let dialog, text, tick;
  const expired = () => {
    saveDrafts();
    dirty.clear(); // or beforeunload would hold the sign-out page back
    location.assign("/sign-in");
  };
  const close = () => {
    clearInterval(tick);
    if (dialog && dialog.open) dialog.close();
  };
  const render = () => {
    const s = Math.max(0, Math.round((deadline - Date.now()) / 1000));
    if (!s) return expired();
    text.textContent = `You'll be signed out in ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}. Anything you haven't saved is kept on this device while you sign back in.`;
  };
  const warn = (seconds) => {
    deadline = Date.now() + seconds * 1000;
    if (!dialog) {
      dialog = document.createElement("dialog");
      dialog.className = "session-dialog";
      dialog.setAttribute("aria-labelledby", "session-title");
      const h = document.createElement("h2");
      h.id = "session-title";
      h.textContent = "Still there?";
      text = document.createElement("p");
      const form = document.createElement("form");
      form.method = "dialog";
      const stay = document.createElement("button");
      stay.className = "btn pri";
      stay.textContent = "Stay signed in";
      stay.addEventListener("click", async (e) => {
        e.preventDefault();
        try {
          const r = await fetch("/api/session/keep", { method: "POST", credentials: "same-origin" });
          if (r.status === 401) return expired();
          if (!r.ok) return;
        } catch {
          return; // offline: leave the dialog up, the person can try again
        }
        close();
        ask();
      });
      form.append(stay);
      dialog.append(h, text, form);
      document.body.append(dialog);
    }
    render();
    if (!dialog.open) {
      dialog.showModal();
      tick = setInterval(render, 1000);
    }
  };
  const ask = async () => {
    let r;
    try {
      r = await fetch("/api/session/left", { method: "POST", credentials: "same-origin" });
    } catch {
      return; // offline: ask again next time
    }
    if (r.status === 401) return seen && expired();
    if (!r.ok) return;
    seen = true;
    const { seconds } = await r.json();
    if (seconds <= 0) return expired();
    if (seconds <= WARN) warn(seconds);
    else close();
  };
  ask();
  setInterval(ask, EVERY);
})();

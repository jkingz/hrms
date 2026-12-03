// Top progress bar and pending submit buttons (#121, design-system §13).
// Plain script, no WebAssembly: it works before the app hydrates and on every form.
(() => {
  const bar = document.createElement("div");
  bar.className = "progress";
  bar.setAttribute("aria-hidden", "true");
  document.documentElement.append(bar);

  let inflight = 0;
  let nav = false; // a full page load is under way; the new page resets everything
  const forms = new Set();
  let timer;

  let navTimer;
  const render = () => {
    bar.classList.toggle("on", nav || inflight > 0);
    // a download or a stopped load never replaces the page, so the bar can't wait for it
    clearTimeout(navTimer);
    if (nav) navTimer = setTimeout(() => ((nav = false), render()), 10000);
  };
  const settle = () => {
    for (const f of forms) {
      delete f.dataset.pending;
      for (const b of f.querySelectorAll("[data-was-enabled]")) {
        b.disabled = false;
        b.removeAttribute("data-was-enabled");
      }
    }
    forms.clear();
    clearTimeout(timer);
  };

  // server functions are fetches, so the bar and the pending state follow them
  const real = window.fetch;
  window.fetch = function (input, init) {
    const url = typeof input === "string" ? input : input.url;
    if (/\/api\/session\//.test(url)) return real.apply(this, arguments); // the timeout poll isn't the person's action
    inflight++;
    render();
    return real.apply(this, arguments).finally(() => {
      inflight--;
      render();
      // after the page has taken the response in
      if (!inflight) setTimeout(settle, 0);
    });
  };

  document.addEventListener(
    "submit",
    (e) => {
      const f = e.target;
      if ("pending" in f.dataset) {
        e.preventDefault();
        e.stopImmediatePropagation(); // a second click or Enter can't send it again
        return;
      }
      f.dataset.pending = "";
      forms.add(f);
      // after the browser has read the form, or the submitter's own value is lost
      setTimeout(() => {
        for (const b of f.querySelectorAll("button:not([type=button]),input[type=submit]")) {
          if (!b.disabled) {
            b.disabled = true;
            b.dataset.wasEnabled = "";
          }
        }
      }, 0);
      // shortcut: a submit that does nothing (stopped by a script, no request) frees the form after 15s, not at once.
      timer = setTimeout(settle, 15000);
      if (!f.method || f.method !== "dialog") nav = true; // a native submit loads a page; a hydrated one clears below
      render();
      setTimeout(() => {
        // a hydrated submit was taken over (defaultPrevented) and is a fetch, not a page load
        if (e.defaultPrevented) {
          nav = false;
          render();
        }
      }, 0);
    },
    true,
  );

  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("a[href]");
    if (!a || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey) return;
    if (a.target === "_blank" || a.origin !== location.origin || a.hasAttribute("download")) return;
    if (a.pathname === location.pathname && a.search === location.search) return;
    nav = true;
    render();
    // a client-side navigation (the router took the click) is not a page load
    setTimeout(() => {
      if (e.defaultPrevented) {
        nav = false;
        render();
      }
    }, 0);
  });

  // Back from the bfcache, or a download that never replaced the page
  window.addEventListener("pageshow", () => {
    nav = false;
    settle();
    render();
  });
})();

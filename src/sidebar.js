
// The sidebar is one fragment shared by every page, fetched rather than
// inlined so a page's weight doesn't grow with the site. Only where there's
// room for it: on a narrow screen the index lists the files instead. Showing
// it is the `has-sidebar` class on the root, which wirrel.css keys off.
const sidebar = document.querySelector(".sidebar");

if (sidebar) {
  const root = document.documentElement;
  const wide = matchMedia("(min-width: 50rem)");
  let state = "unloaded";
  const fit = () => {
    root.classList.toggle("has-sidebar", wide.matches && state !== "failed");
    if (wide.matches && state === "unloaded") load();
  };

  // Hosts serve a route as `/a/`, `/a`, or `/a/index.html`.
  const route = (path) => path.replace(/index\.html$/, "").replace(/\/?$/, "/");

  const load = () => {
    state = "loading";
    fetch(sidebar.dataset.src)
      .then((res) => (res.ok ? res.text() : Promise.reject(new Error(res.status))))
      .then((html) => {
        state = "loaded";
        sidebar.innerHTML = html;
        const here = route(location.pathname);
        const link = [...sidebar.querySelectorAll("a")].find(
          (a) => route(new URL(a.href).pathname) === here,
        );
        if (!link) return;
        link.setAttribute("aria-current", "page");
        for (let d = link.closest("details"); d; d = d.parentElement.closest("details")) {
          d.open = true;
        }
        link.scrollIntoView({ block: "nearest" });
      })
      .catch((err) => {
        state = "failed";
        fit();
        console.warn(`wirrel: no sidebar; fetching ${sidebar.dataset.src} failed: ${err}`);
      });
  };

  fit();
  wide.addEventListener("change", fit);

  // The edge drags to resize, by pointer or arrow keys; a double click
  // resets. The width is the `--sidebar-width` wirrel.css sizes the sidebar
  // and the page's offset by, remembered across pages and visits. The bounds
  // match the clamp there, so the handle never drifts past the edge.
  const key = "wirrel.sidebar-width";
  const rem = parseFloat(getComputedStyle(root).fontSize);
  const handle = document.createElement("div");
  handle.className = "sidebar-handle";
  handle.tabIndex = 0;
  handle.setAttribute("role", "separator");
  handle.setAttribute("aria-orientation", "vertical");
  handle.setAttribute("aria-label", "resize files");
  handle.title = "drag to resize, double-click to reset";
  sidebar.after(handle);

  const store = (f) => {
    try {
      return f(localStorage);
    } catch {} // Storage can be off, as on a page opened from disk.
  };
  const width = () => sidebar.getBoundingClientRect().width;
  const describe = () => {
    handle.setAttribute("aria-valuemin", 10 * rem);
    handle.setAttribute("aria-valuemax", Math.round(innerWidth / 2));
    handle.setAttribute("aria-valuenow", Math.round(width()));
  };
  const resize = (px) => {
    px = Math.round(Math.min(Math.max(px, 10 * rem), innerWidth / 2));
    root.style.setProperty("--sidebar-width", `${px}px`);
    describe();
    return px;
  };
  const save = (px) => store((s) => s.setItem(key, px));

  const saved = Number(store((s) => s.getItem(key)));
  if (saved) resize(saved);
  describe();
  addEventListener("resize", describe);

  handle.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault(); // no text selection while dragging
    handle.setPointerCapture(e.pointerId);
    handle.dataset.dragging = "";
  });
  handle.addEventListener("pointermove", (e) => {
    if (handle.hasPointerCapture(e.pointerId)) resize(e.clientX);
  });
  handle.addEventListener("lostpointercapture", () => {
    delete handle.dataset.dragging;
    save(Math.round(width()));
  });
  handle.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: -rem, ArrowRight: rem }[e.key];
    if (!step) return;
    e.preventDefault();
    save(resize(width() + step * (e.shiftKey ? 4 : 1)));
  });
  handle.addEventListener("dblclick", () => {
    root.style.removeProperty("--sidebar-width");
    store((s) => s.removeItem(key));
    describe();
  });
}

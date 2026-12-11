// actix-web-livereload client.
//
// Polls the server for its boot id. While the server is unreachable an
// overlay is shown; once it answers with a different boot id (it restarted),
// the page reloads. Configured via data attributes on its own <script> tag.
//
// Events dispatched on `document`:
//   livereload:disconnected, livereload:connected, livereload:reload
(() => {
  // Pages swapped in by htmx (hx-boost), Turbo & co. re-run this script:
  // keep a single watcher per document.
  if (window.__actixWebLiveReload) return;
  window.__actixWebLiveReload = true;

  const script = document.currentScript;
  const bootId = script.dataset.bootId;
  const endpoint = script.dataset.endpoint;
  const interval = Number(script.dataset.interval) || 1000;
  const timeout = Math.max(interval, 3000);
  const showOverlay = script.dataset.overlay !== "false";

  const emit = (name) => document.dispatchEvent(new CustomEvent(name));

  let overlay = null;

  function createOverlay() {
    const backdrop = document.createElement("div");
    Object.assign(backdrop.style, {
      position: "fixed",
      inset: "0",
      zIndex: "2147483647",
      display: "flex",
      alignItems: "center",
      justifyContent: "center",
      background: "rgba(0, 0, 0, 0.45)",
      font: "15px/1.4 system-ui, sans-serif",
    });
    const box = document.createElement("div");
    Object.assign(box.style, {
      display: "flex",
      alignItems: "center",
      gap: "12px",
      padding: "16px 20px",
      borderRadius: "10px",
      background: "#fff",
      color: "#222",
      boxShadow: "0 8px 30px rgba(0, 0, 0, 0.3)",
    });
    const spinner = document.createElement("div");
    Object.assign(spinner.style, {
      width: "18px",
      height: "18px",
      border: "3px solid #ccc",
      borderTopColor: "#555",
      borderRadius: "50%",
    });
    // Web Animations API: no stylesheet needed, so strict CSPs are fine.
    spinner.animate([{ transform: "rotate(0)" }, { transform: "rotate(360deg)" }], {
      duration: 800,
      iterations: Infinity,
    });
    const text = document.createElement("span");
    text.textContent = "Server unavailable — reloading when it is back…";
    box.append(spinner, text);
    backdrop.append(box);
    return backdrop;
  }

  let down = false;

  function setDown(value) {
    if (value === down) return;
    down = value;
    emit(value ? "livereload:disconnected" : "livereload:connected");
    if (!showOverlay) return;
    if (value) {
      overlay = createOverlay();
      document.body.append(overlay);
    } else {
      overlay?.remove();
      overlay = null;
    }
  }

  async function check() {
    try {
      const res = await fetch(endpoint, {
        cache: "no-store",
        signal: AbortSignal.timeout(timeout),
      });
      // A new boot id, or no endpoint at all (live reload switched off),
      // means the server restarted since this page was rendered.
      if (!res.ok || (await res.text()) !== bootId) {
        emit("livereload:reload");
        location.reload();
        return;
      }
      setDown(false);
    } catch (_) {
      setDown(true);
    }
    setTimeout(check, interval);
  }

  setTimeout(check, interval);
})();

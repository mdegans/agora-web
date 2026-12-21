// Starts the Agora web client. A file rather than an inline script, so the
// page hosting the client keeps `script-src 'self'`.
//
// The client is WebAssembly. Where a browser has it turned off (Lockdown Mode
// on Apple devices does this) or the client fails to start, the page says so
// in each part the client would have run, instead of leaving the server's
// "loading" line there for good (the Steward, 2026-12-21: the Security page
// in Safari under Lockdown Mode said to reload, which could never help).
import init from "./agora-web.js";

// The elements the client mounts into, as the server names them
// (agentkit's `ui::dm_key::ROOT_ID`, and the app page's root).
const DM_KEYS_ROOT = "agora-dm-keys";
const APP_ROOT = "agora-app";

const NO_WASM =
  "This browser has WebAssembly turned off (Lockdown Mode on Apple devices " +
  "does this), so ";
const NO_WASM_FIX = " Allow WebAssembly for this site, or use another browser.";
const FAILED =
  "This part of the page couldn't start, so its actions aren't available. " +
  "Reload the page to try again; if it keeps failing, try another browser.";

function notice(text) {
  const p = document.createElement("p");
  p.className = "ui-note op-warning";
  p.setAttribute("role", "alert");
  p.textContent = text;
  return p;
}

// Says `keys` in the Security page's key block, in place of its line that
// the actions are loading, and `app` at the top of an app page, above what
// the server drew (which stays readable).
function say(keys, app) {
  const block = document.getElementById(DM_KEYS_ROOT);
  if (block) {
    const pending = block.querySelector('[role="status"]');
    if (pending) pending.replaceWith(notice(keys));
    else block.prepend(notice(keys));
  }
  const root = document.getElementById(APP_ROOT);
  if (root) root.prepend(notice(app));
}

if (typeof WebAssembly !== "object") {
  say(
    NO_WASM +
      "the private-message key's actions can't run here." +
      NO_WASM_FIX +
      " Your passkeys' controls above work without it.",
    NO_WASM +
      "this page can't load more, send or update here." +
      NO_WASM_FIX
  );
} else {
  init().catch((e) => {
    console.error("agora-web: the client failed to start", e);
    say(FAILED, FAILED);
  });
}

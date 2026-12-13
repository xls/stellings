// Play game audio even when an iPhone's ring/silent switch is on silent (Safari 16.4 and later).
try {
  if (navigator.audioSession) navigator.audioSession.type = "playback";
} catch (e) {}
// Loads the wasm module and handles fullscreen, orientation lock and the rotate hint.
// Startup errors after the module loads are shown by the wasm code itself.
import init from "./stellings.js?v=__BUILD__";

function fail(detail) {
  document.getElementById("error-detail").textContent = String(detail);
  document.getElementById("error").hidden = false;
  document.getElementById("loading").hidden = true;
}

// ---- fullscreen ----

const root = document.documentElement;
const canFullscreen = !!(root.requestFullscreen || root.webkitRequestFullscreen);

function fullscreenElement() {
  return document.fullscreenElement || document.webkitFullscreenElement || null;
}

async function enterFullscreen() {
  try {
    if (root.requestFullscreen) {
      await root.requestFullscreen({ navigationUI: "hide" });
    } else if (root.webkitRequestFullscreen) {
      root.webkitRequestFullscreen();
    }
  } catch (e) {
    // Fullscreen refused, for example on iPhone Safari. The game still runs.
  }
  try {
    // Android Chrome locks in fullscreen. iOS Safari has no lock and rejects or lacks it.
    if (screen.orientation && screen.orientation.lock) {
      await screen.orientation.lock("landscape");
    }
  } catch (e) {
    // Orientation lock not supported here.
  }
}

async function exitFullscreen() {
  try {
    if (document.exitFullscreen) {
      await document.exitFullscreen();
    } else if (document.webkitExitFullscreen) {
      document.webkitExitFullscreen();
    }
  } catch (e) {
    // Already out of fullscreen.
  }
}

const standalone =
  matchMedia("(display-mode: fullscreen)").matches ||
  matchMedia("(display-mode: standalone)").matches ||
  navigator.standalone === true;

// Phones and tablets: the first tap goes fullscreen and locks landscape.
if (canFullscreen && !standalone) {
  const firstTouch = (e) => {
    if (e.pointerType === "mouse") return;
    document.removeEventListener("pointerdown", firstTouch, true);
    if (!fullscreenElement()) enterFullscreen();
  };
  document.addEventListener("pointerdown", firstTouch, true);
}

// Desktop browsers: a small corner button toggles fullscreen.
const fsButton = document.getElementById("fullscreen");
if (canFullscreen && !standalone) {
  fsButton.hidden = false;
  fsButton.addEventListener("pointerdown", (e) => e.stopPropagation());
  fsButton.addEventListener("click", () => {
    if (fullscreenElement()) exitFullscreen();
    else enterFullscreen();
    fsButton.blur();
  });
}

// ---- visible area ----

// iOS Safari in landscape shifts the visible area by the address bar while a
// position: fixed canvas stays on the layout viewport, so taps land an address-bar
// height away from what is drawn. Pin the canvas to the visual viewport instead.
const canvasEl = document.getElementById("game");
const vv = window.visualViewport;

function pinCanvas() {
  if (window.scrollX || window.scrollY) window.scrollTo(0, 0);
  if (!vv) return;
  const st = canvasEl.style;
  st.left = vv.offsetLeft + "px";
  st.top = vv.offsetTop + "px";
  st.width = vv.width + "px";
  st.height = vv.height + "px";
}

if (vv) {
  vv.addEventListener("resize", pinCanvas);
  vv.addEventListener("scroll", pinCanvas);
}
window.addEventListener("resize", pinCanvas);
window.addEventListener("orientationchange", () => {
  pinCanvas();
  // iOS settles the toolbars after the rotation animation
  setTimeout(pinCanvas, 300);
  setTimeout(pinCanvas, 1000);
});
pinCanvas();

// ---- rotate hint ----

const rotate = document.getElementById("rotate");
const coarse = matchMedia("(pointer: coarse)");
const portrait = matchMedia("(orientation: portrait)");
let rotateDismissed = sessionStorage.getItem("stellings-rotate-dismissed") === "1";

function updateRotateHint() {
  rotate.hidden = rotateDismissed || !(coarse.matches && portrait.matches);
}

document.getElementById("rotate-close").addEventListener("click", () => {
  rotateDismissed = true;
  sessionStorage.setItem("stellings-rotate-dismissed", "1");
  updateRotateHint();
});
rotate.addEventListener("pointerdown", (e) => e.stopPropagation());
portrait.addEventListener("change", updateRotateHint);
coarse.addEventListener("change", updateRotateHint);
updateRotateHint();

// ---- start ----

if (typeof WebAssembly !== "object") {
  fail("WebAssembly is not available in this browser.");
} else {
  // the version query keeps the JS glue and the wasm from different builds apart in browser caches
  init({ module_or_path: new URL("./stellings_bg.wasm?v=__BUILD__", import.meta.url) }).catch((e) => {
    console.error(e);
    fail(e && e.message ? e.message : e);
  });
}

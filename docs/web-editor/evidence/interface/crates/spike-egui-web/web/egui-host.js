const $ = (id) => document.getElementById(id);
const r = { state: "starting", canvas_contexts_requested: [], eframe_adapter: null, errors: [] };
const publish = () => window.hwSet?.("egui", r);
globalThis.__eguiEvents = [];
globalThis.__eguiState = null;
let measuring = false;
let sawRunning = false;
let started = false;

function props(obj) {
  const out = {};
  if (!obj) return out;
  for (const key in obj) {
    const v = obj[key];
    if (["string", "number", "boolean"].includes(typeof v)) out[key] = v;
  }
  return out;
}
function describeAdapter(adapter) {
  return {
    info: props(adapter.info),
    isFallbackAdapter_on_info: adapter.info?.isFallbackAdapter ?? "not exposed",
    isFallbackAdapter_on_adapter: adapter.isFallbackAdapter ?? "not exposed",
  };
}

const status = (text, cls = "") => {
  $("egui-status").textContent = text;
  $("egui-status").className = "status " + cls;
};
const errText = (e) => (e?.name ? e.name + ": " : "") + (e?.message ?? String(e));
function addError(text) {
  if (r.errors.length < 20 && !r.errors.includes(text)) r.errors.push(text);
}

const getContext = HTMLCanvasElement.prototype.getContext;
HTMLCanvasElement.prototype.getContext = function (type, ...rest) {
  const context = getContext.call(this, type, ...rest);
  if (this.id === "app") r.canvas_contexts_requested.push({ type, returned: context ? context.constructor.name : null });
  return context;
};
if (globalThis.GPUAdapter) {
  const requestDevice = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = function (descriptor) {
    if (String(descriptor?.label).startsWith("egui")) {
      try {
        r.eframe_adapter = describeAdapter(this);
      } catch (e) {
        addError("could not read eframe's adapter info: " + errText(e));
      }
    }
    return requestDevice.call(this, descriptor);
  };
}

function poll() {
  while (globalThis.__eguiEvents.length) {
    const e = JSON.parse(globalThis.__eguiEvents.shift());
    addError(e.kind + ": " + e.message);
  }
  const state = globalThis.__eguiState ? JSON.parse(globalThis.__eguiState) : null;
  if (state) {
    r.app = state;
    started = true;
    const validation = Object.entries(state.setup_validation ?? {});
    for (const [path, message] of validation) {
      if (message !== "no validation error") addError("display path " + path + ": " + message);
    }
    const badContext = r.canvas_contexts_requested.some((c) => c.type !== "webgpu" || !c.returned);
    if (badContext) addError("the egui canvas asked for something other than a working webgpu context");
    const frameText = "Backend reported by eframe: " + state.adapter.backend +
      "\nCanvas contexts: " + JSON.stringify(r.canvas_contexts_requested) +
      "\neframe's adapter (from JS): " + JSON.stringify(r.eframe_adapter) +
      "\nDisplay path setup: " + JSON.stringify(state.setup_validation) +
      "\nFrames: " + state.frames;
    r.state = r.errors.length ? "running with errors" : "running";
    status((r.errors.length ? "ERRORS: " + r.errors.join("\n") + "\n" : "") + frameText, r.errors.length ? "fail" : "pass");
    const m = state.frame_intervals;
    if (m?.state === "running") sawRunning = true;
    if (m?.state === "done" && measuring && sawRunning) measuring = false;
    $("measure").disabled = measuring;
    if (m?.state === "done" && !measuring) {
      $("measure-status").textContent = "Frame intervals, not GPU time: median " + m.median_ms.toFixed(2) + " ms, 95th percentile " +
        m.p95_ms.toFixed(2) + " ms, " + m.samples + " samples, path " + m.display_path +
        ", frames with a slider change: " + m.frames_where_pattern_slider_or_EV_changed +
        (m.page_was_hidden_during_run ? ". INVALID: the tab was hidden." : ".");
    }
  } else if (r.errors.length) {
    r.state = "failed";
    status("FAILED (no WebGL fallback is used): " + r.errors.join("\n"), "fail");
  }
  const canvas = $("app");
  r.canvas = {
    pixels: [canvas.width, canvas.height],
    css_pixels: [canvas.clientWidth, canvas.clientHeight],
    device_pixel_ratio: window.devicePixelRatio,
  };
  publish();
}
$("measure").addEventListener("click", () => {
  measuring = true;
  sawRunning = false;
  $("measure").disabled = true;
  $("measure-status").textContent = "Measuring for 10 seconds. Keep dragging Pattern scale.";
  globalThis.__eguiMeasure = true;
});
setInterval(poll, 500);
setTimeout(() => {
  if (!started && !r.errors.length) addError("eframe drew no frame within 30 seconds");
}, 30000);

try {
  if (!window.isSecureContext) throw new Error("not a secure context; use HTTPS or localhost");
  if (!navigator.gpu) throw new Error("navigator.gpu is missing; not starting, because this test never falls back to WebGL");
  status("Loading the egui wasm...");
  const { default: init } = await import("./egui/spike-egui-web.js");
  await init({ module_or_path: new URL("./egui/spike-egui-web_bg.wasm", import.meta.url) });
  r.wasm_loaded = true;
} catch (e) {
  addError(errText(e));
}
poll();

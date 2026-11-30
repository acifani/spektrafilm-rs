// The page has only one GPU device. eframe creates it, and wgpu gives no access
// to it. So keep it here when it is created.
let device;

// Resolves with the reason if the device is lost. The page never destroys it,
// so "destroyed" is an error like any other reason.
const deviceLost = new Promise((resolve) => {
  if (!globalThis.GPUAdapter) return;
  const requestDevice = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    device = await requestDevice.apply(this, args);
    device.lost.then(({ reason, message }) => resolve(`${reason}: ${message}`));
    return device;
  };
});

export function waitForLoss() {
  return deviceLost;
}

// Resolves when the GPU has finished all the work submitted so far. Nothing is
// read back. wgpu 24 does not have this for browsers.
export async function workDone() {
  await device.queue.onSubmittedWorkDone();
}

// Ask for the same kind of adapter that the editor will use. No device is
// created here.
export async function checkGpu() {
  if (!navigator.gpu) return "no-webgpu";
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
  if (!adapter) return "no-adapter";
  // Older browsers have the flag on the adapter itself. Software adapters are
  // only known from this flag, so an adapter without it counts as hardware.
  const fallback = adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter;
  return fallback ? "fallback" : "ok";
}

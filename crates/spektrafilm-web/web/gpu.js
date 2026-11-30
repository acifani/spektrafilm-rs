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

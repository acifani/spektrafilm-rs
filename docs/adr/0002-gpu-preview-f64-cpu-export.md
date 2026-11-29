# Use the GPU for previews and the f64 CPU engine for exports

WGSL has no f64, so the GPU can provide fast previews but cannot run the engine at f64. The browser preview uses the f32 GPU engine, and export runs the f64 CPU engine in WebAssembly. An export can therefore differ slightly from its preview and take longer to render.

## Consequences

- Each path has its own accuracy limit, and both are measured against the native f64 reference.
- The speed of a 40 MP f64 export is a known risk. If export is too slow, bring the options to the owner before you change its precision.

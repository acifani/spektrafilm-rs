const paths = [
  "data/profiles/kodak_gold_200.json",
  "data/profiles/kodak_portra_endura.json",
  "data/filters/neutral_print_filters.json",
  "data/luts/spectral_upsampling/irradiance_xy_tc.npy",
];

async function load(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(path + " returned " + response.status);
  return new Uint8Array(await response.arrayBuffer());
}

let session;
let reference;
let wasmMemory;
self.onmessage = async ({ data: { fullSize, threads } }) => {
  const started = performance.now();
  function progress(stage, memory) {
    if (memory) wasmMemory = memory;
    self.postMessage({
      progress: { stage, ms: performance.now() - started, wasmBytes: wasmMemory?.buffer.byteLength },
    });
  }
  try {
    if (!session) {
      progress("load");
      const mode = threads === 1 ? "single" : "threaded";
      const [wasm, files, native] = await Promise.all([
        import("./" + mode + "/browser_export.js"),
        Promise.all(paths.map(load)),
        load("repeatable.f64"),
      ]);
      wasmMemory = (await wasm.default()).memory;
      if (threads > 1) {
        progress("thread_pool");
        await wasm.initThreadPool(threads);
      }
      session = new wasm.Export(files);
      reference = native;
    }
    const checksum = session.render(fullSize ? undefined : reference, progress);
    self.postMessage({ result: { threads: session.threads(), checksum } });
  } catch (error) {
    progress("failed");
    self.postMessage({
      result: { error: String(error), stack: error instanceof Error ? error.stack : undefined },
    });
  }
};

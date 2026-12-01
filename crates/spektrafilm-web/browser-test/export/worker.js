import init, { Export } from "./browser_export.js";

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
self.onmessage = async ({ data: { fullSize } }) => {
  const events = [];
  const started = performance.now();
  function progress(stage, memory) {
    const event = { stage, ms: performance.now() - started, wasmBytes: memory?.buffer.byteLength };
    events.push(event);
    self.postMessage({ progress: event });
  }
  try {
    if (!session) {
      progress("load");
      const [files, native] = await Promise.all([
        Promise.all(paths.map(load)),
        load("repeatable.f64"),
        init(),
      ]);
      session = new Export(files);
      reference = native;
    }
    const checksum = session.render(fullSize ? undefined : reference, progress);
    self.postMessage({ result: { events, threads: session.threads(), checksum } });
  } catch (error) {
    self.postMessage({ result: { events, error: String(error) } });
  }
};

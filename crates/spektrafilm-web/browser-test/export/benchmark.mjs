import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { cpus, hostname, loadavg, platform, release, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { chromium, webkit } from "playwright-core";

import { serve } from "../../web.mjs";

const [site, output, channel = "chrome"] = process.argv.slice(2);
const makeBrowser = channel === "webkit" ? webkit : chromium;
const report = {
  channel,
  machine: {
    hostname: hostname(),
    platform: platform(),
    release: release(),
    cpu: cpus()[0]?.model,
    cpus: cpus().length,
    ramBytes: totalmem(),
    load: loadavg(),
  },
  memoryMetric: "WebAssembly linear memory capacity (excludes browser and JS heap)",
  runs: [],
};

const server = await serve(resolve(site), 0);
const address = "http://127.0.0.1:" + server.address().port;
let browser;
try {
  browser = await makeBrowser.launch(channel === "webkit" ? {} : { channel });
  report.version = browser.version();
  // Run the two configurations on the same machine sequentially.
  for (const fullSize of [false, true]) {
    for (const threads of [1, 2]) {
      await measurePair(fullSize, threads);
    }
  }
  assert.ok(report.runs.filter((run) => !run.fullSize).every((run) => !run.error),
    "a small reference check failed");
} catch (error) {
  report.error = String(error);
  throw error;
} finally {
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, channel + ".json"), JSON.stringify(report, null, 2) + "\n");
  await browser?.close();
  server.close();
}

async function measurePair(fullSize, threads) {
  const page = await browser.newPage();
  let progress;
  let errors;
  // Retain the last completed stage even if the browser renderer exits.
  await page.exposeFunction("recordExportProgress", (event) => progress.push(event));
  page.on("console", (message) => {
    if (message.type() === "error") errors?.push(message.text());
  });
  page.on("pageerror", (error) => errors?.push(String(error)));
  try {
    await page.goto(address);
    const environment = await page.evaluate(() => ({
      userAgent: navigator.userAgent,
      crossOriginIsolated,
      browserCpus: navigator.hardwareConcurrency,
    }));
    Object.assign(report, environment);
    let restart = true;
    for (const attempt of [0, 1]) {
      const run = attempt === 0 ? "first" : restart ? "retry" : "repeat";
      if (restart) {
        try {
          await page.evaluate(() => {
            window.worker?.terminate();
            window.worker = new Worker("worker.js", { type: "module" });
          });
        } catch (error) {
          const entry = { fullSize, requestedThreads: threads, run, error: String(error) };
          report.runs.push(entry);
          console.log(JSON.stringify(entry));
          break;
        }
      }
      progress = [];
      errors = [];
      const result = await page.evaluate(measureExport, { fullSize, threads })
        .catch((error) => ({ error: String(error) }));
      const peakWasmBytes = Math.max(0, ...progress.map(({ wasmBytes }) => wasmBytes ?? 0));
      const stages = progress.map((event, index) => {
        const next = progress[index + 1];
        return { ...event, durationMs: next && next.ms - event.ms };
      });
      const entry = { fullSize, requestedThreads: threads, run, peakWasmBytes, stages, errors, ...result };
      report.runs.push(entry);
      console.log(JSON.stringify(entry));
      restart = Boolean(result.error);
      if (restart) continue;
      assert.equal(result.threads, threads, "wrong number of Rayon threads");
      assert.equal(progress.at(-1)?.stage, "complete");
      assert.match(result.checksum, /^[0-9a-f]{16}$/);
      if (fullSize) assert.ok(result.ticks > 0, "page did not run its heartbeat during export");
    }
  } finally {
    await page.close();
  }
}

function measureExport({ fullSize, threads }) {
  return new Promise((resolve) => {
    const started = performance.now();
    let previousTick = started;
    let ticks = 0;
    let maxGapMs = 0;
    let recorded = Promise.resolve();
    const heartbeat = setInterval(() => {
      const now = performance.now();
      maxGapMs = Math.max(maxGapMs, now - previousTick);
      previousTick = now;
      ticks++;
    }, 20);
    const finish = (result) => {
      clearInterval(heartbeat);
      clearTimeout(timeout);
      const finished = performance.now();
      maxGapMs = Math.max(maxGapMs, finished - previousTick);
      recorded.then(
        () => resolve({ elapsedMs: finished - started, ticks, maxGapMs, ...result }),
        (error) => resolve({ error: String(error) }),
      );
    };
    const timeout = setTimeout(() => {
      window.worker.terminate();
      finish({ error: "worker timed out" });
    }, 300_000);
    window.worker.onmessage = ({ data }) => {
      if (data.progress) {
        recorded = recorded.then(() => window.recordExportProgress(data.progress));
      } else {
        finish(data.result);
      }
    };
    window.worker.onerror = (error) => finish({ error: error.message || "worker stopped" });
    window.worker.postMessage({ fullSize, threads });
  });
}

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
  machine: { hostname: hostname(), platform: platform(), release: release(), cpu: cpus()[0]?.model, cpus: cpus().length, ramBytes: totalmem(), load: loadavg() },
  runs: [],
};
const server = await serve(resolve(site), 0);
let browser;
try {
  browser = await makeBrowser.launch(channel === "webkit" ? {} : { channel });
  report.version = browser.version();
  report.browserProcessMemory = "not sampled; wasmBytes is WebAssembly linear memory capacity";
  for (const fullSize of [false, true]) {
    const page = await browser.newPage();
    await page.goto("http://127.0.0.1:" + server.address().port);
    report.userAgent = await page.evaluate(() => navigator.userAgent);
    await page.evaluate(() => { window.worker = new Worker("worker.js", { type: "module" }); });
    try {
      for (const run of ["first", "repeat"]) {
        const result = await page.evaluate((fullSize) => new Promise((resolve) => {
          const progress = [];
          const started = performance.now();
          let previousTick = started;
          let ticks = 0;
          let maxGapMs = 0;
          const heartbeat = setInterval(() => {
            const now = performance.now();
            maxGapMs = Math.max(maxGapMs, now - previousTick);
            previousTick = now;
            ticks++;
          }, 20);
          const finish = (result) => {
            clearInterval(heartbeat);
            clearTimeout(timeout);
            resolve({ elapsedMs: performance.now() - started, ticks, maxGapMs, progress, ...result });
          };
          const timeout = setTimeout(() => {
            window.worker.terminate();
            finish({ error: "worker timed out" });
          }, 300_000);
          window.worker.onmessage = ({ data }) => {
            if (data.progress) progress.push(data.progress);
            else finish(data.result);
          };
          window.worker.onerror = (error) => finish({ error: error.message || "worker stopped" });
          window.worker.postMessage({ fullSize });
        }).catch((error) => ({ error: String(error) })), fullSize);
        report.runs.push({ fullSize, run, ...result });
        console.log(JSON.stringify(report.runs.at(-1)));
        if (result.error) {
          if (!fullSize) throw new Error(result.error);
          break;
        }
        assert.equal(result.threads, 1, "single-thread build must use one thread");
        assert.equal(result.progress.at(-1).stage, "complete");
        assert.match(result.checksum, /^[0-9a-f]{16}$/);
        if (fullSize) assert.ok(result.ticks > 0, "page did not run its heartbeat during export");
      }
    } finally {
      await page.close();
    }
  }
} catch (error) {
  report.error = String(error);
  throw error;
} finally {
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, channel + ".json"), JSON.stringify(report, null, 2) + "\n");
  await browser?.close();
  server.close();
}

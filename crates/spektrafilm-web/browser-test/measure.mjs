import assert from "node:assert/strict";
import { availableParallelism, cpus, release, totalmem } from "node:os";
import { setTimeout as delay } from "node:timers/promises";

import { PNG } from "pngjs";

const sample = { x: 320, y: 320, width: 16, height: 16 };

async function sampleRed(page, timeout = 15000) {
  const image = PNG.sync.read(await page.screenshot({ clip: sample, timeout }));
  let red = 0;
  for (let i = 0; i < image.data.length; i += 4) red += image.data[i];
  return red / (sample.width * sample.height);
}

// The capture can happen anywhere between the start and end of a screenshot.
// Keep both bounds on the interval rather than reporting a precise frame time.
async function untilVisible(page, action, matches) {
  const start = performance.now();
  const deadline = start + 90000;
  await action();
  const actionEnd = performance.now();
  let earliest = 0;
  while (performance.now() < deadline) {
    const captureStart = performance.now();
    if (matches(await sampleRed(page, Math.max(1, deadline - captureStart)))) {
      return { earliestMs: earliest, latestMs: performance.now() - start };
    }
    earliest = Math.max(0, captureStart - actionEnd);
    await delay(10);
  }
  const messages = await page.locator("#message, #status, #film-status").allTextContents();
  throw new Error(`The expected preview was not visible within 90 seconds. ${messages.join(" ")}`);
}

async function calibrate(browser) {
  const page = await browser.newPage({ viewport: { width: 1000, height: 800 } });
  try {
    await page.setContent('<body style="margin:0;background:#000;height:100vh"></body>');
    await page.evaluate(() => {
      addEventListener("click", () => {
        setTimeout(() => { document.body.style.background = "#fff"; }, 250);
      }, { once: true });
    });
    assert.equal(await sampleRed(page), 0);
    const interval = await untilVisible(page, () => page.mouse.click(10, 10), (red) => red === 255);
    assert.ok(interval.earliestMs <= 250 && interval.latestMs >= 250, "the bounds missed the known delay");
    return { delayMs: 250, ...interval, intervalWidthMs: interval.latestMs - interval.earliestMs };
  } finally {
    await page.close();
  }
}

// Record the allocated WebAssembly linear memory. This excludes the browser's
// other allocations and the WebGPU device.
function watchMemory() {
  for (const name of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[name];
    WebAssembly[name] = async function (...args) {
      const result = await original.apply(this, args);
      const memory = (result.instance ?? result).exports.memory;
      if (memory) globalThis.editorMemoryBytes = () => memory.buffer.byteLength;
      return result;
    };
  }
}

function percentiles(samples) {
  const percentile = (values, p) => values.toSorted((a, b) => a - b)[Math.ceil(p * values.length) - 1];
  const bound = (key) => samples.map((sample) => sample[key]);
  const interval = (p) => ({
    earliestMs: percentile(bound("earliestMs"), p),
    latestMs: percentile(bound("latestMs"), p),
  });
  return { count: samples.length, median: interval(0.5), p95: interval(0.95), samples };
}

export async function measure({ browser, channel, origin, png, printX, printY, hardware, save }) {
  const report = {
    machine: {
      platform: process.platform,
      version: release(),
      arch: process.arch,
      cpu: cpus()[0]?.model,
      threads: availableParallelism(),
      memoryBytes: totalmem(),
    },
    browser: { channel, version: browser.version() },
    calibration: await calibrate(browser),
    photos: [],
  };
  for (const [width, height] of [[1600, 1250], [8000, 5000]]) {
    const photo = { width, height };
    report.photos.push(photo);
    const context = await browser.newContext({
      viewport: { width: 1000, height: 800 },
      deviceScaleFactor: 1,
    });
    try {
      const page = await context.newPage();
      await page.addInitScript(watchMemory);
      await page.goto(origin);
      await page.waitForFunction(() => {
        const message = document.querySelector("#message");
        return message.hidden || !message.textContent.startsWith("Loading the editor");
      });
      const alert = page.getByRole("alert");
      if (await alert.isVisible()) throw new Error(await alert.textContent());
      if (!report.browser.userAgent) {
        const info = await page.evaluate(async () => {
          const adapter = await navigator.gpu?.requestAdapter({ powerPreference: "high-performance" });
          return {
            userAgent: navigator.userAgent,
            adapter: adapter
              ? {
                  info: JSON.parse(JSON.stringify(adapter.info ?? {})),
                  isFallbackAdapter:
                    adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter ?? null,
                }
              : null,
          };
        });
        report.browser.userAgent = info.userAgent;
        report.browser.adapter = info.adapter;
      }
      await page.locator("#film-status", { hasText: "Film ready" }).waitFor({ state: "attached" });
      photo.wasmBytesBefore = await page.evaluate(() => globalThis.editorMemoryBytes?.());
      const data = png(width, height, () => [128, 128, 128]);
      photo.inputBytes = data.length;
      const midgray = (red) => red >= 108 && red <= 134;
      assert.equal(midgray(await sampleRed(page)), false, "the empty editor matched the expected preview");
      photo.open = await untilVisible(page, () => page.locator("#file").setInputFiles({
        name: `gray-${width}.png`, mimeType: "image/png", buffer: data,
      }), midgray);
      photo.wasmBytesAfter = await page.evaluate(() => globalThis.editorMemoryBytes?.());
      photo.status = await page.locator("#film-status").textContent();
      if (width === 1600) {
        const change = (value) => untilVisible(
          page,
          () => page.mouse.click(printX(value), printY),
          value === 1 ? midgray : (red) => red >= 32 && red <= 60,
        );
        photo.firstEdit = percentiles([await change(2)]);
        const repeats = [];
        const count = hardware ? 60 : 5;
        for (let i = 0; i < count; i++) repeats.push(await change(i % 2 === 0 ? 1 : 2));
        photo.repeatEdits = percentiles(repeats);
      }
    } catch (error) {
      photo.error = String(error);
    } finally {
      await context.close();
    }
  }
  save(report);
  assert.ok(report.photos[0].repeatEdits, report.photos[0].error);
}

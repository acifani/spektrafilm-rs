// Tests the built page on a software WebGPU adapter in a Chromium browser.
//
// Build both versions of the page with web.mjs first. Screenshots are saved in
// target/web/screenshots.

import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cpus, release, tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright-core";
import { PNG } from "pngjs";

import { dataFiles, serve, siteDirectory } from "../web.mjs";
import { measure } from "./measure.mjs";

// The photo colors, and the film colors that the CPU engine makes from them. A
// test in src/film.rs checks this file.
const COLORS = JSON.parse(readFileSync(new URL("film-colors.json", import.meta.url)));
const PATCH = COLORS.patch;
// How far the average color of a patch on screen may be from the CPU engine's,
// in 8-bit steps. Grain and glare are random, and the GPU and the CPU use
// different random numbers, but each average covers 4096 pixels. That also
// evens out most of the rounding to whole steps. The largest difference in the
// first CI run was 0.22.
const FILM_LIMIT = 0.5;
// How much the gray patch must change, in 8-bit steps, when print exposure
// doubles or halves. In the CPU engine, it changes by about 75.
const GRAY_CHANGE = 50;
const ERROR_FILL = [110, 24, 24];
// Four sRGB colors per file, in reading order. The two files share no color, so
// a preview left over from the other file cannot pass.
const PNG_COLORS = COLORS.png.input;
const TIFF_COLORS = COLORS.tiff.input;

const screenshots = fileURLToPath(new URL("../../../target/web/screenshots", import.meta.url));
// The CI cache can bring back older ones.
rmSync(screenshots, { recursive: true, force: true });
mkdirSync(screenshots, { recursive: true });
const files = mkdtempSync(join(tmpdir(), "spektrafilm-browser-test-"));

const normal = await serve(siteDirectory(false), 0);
const software = await serve(siteDirectory(true), 0);
const address = (server, host = "127.0.0.1") => `http://${host}:${server.address().port}`;

const channel = process.env.SPEKTRAFILM_BROWSER ?? "chrome";
const cdp = process.env.SPEKTRAFILM_CDP;
const measuring = process.argv.includes("--measure");
const probing = process.argv.includes("--probe");
const hardware = probing || (measuring && (!!cdp || process.env.SPEKTRAFILM_HARDWARE === "1"));
const browser = cdp
  ? await chromium.connectOverCDP(cdp)
  : await chromium.launch({
  channel,
  headless: !hardware || !!process.env.CI,
  args: hardware ? [] : [
    // Together, these options give Chrome a software WebGPU adapter, and
    // screenshots include what it draws.
    "--enable-unsafe-webgpu",
    "--ignore-gpu-blocklist",
    ...(process.platform === "linux" ? ["--enable-features=Vulkan", "--use-vulkan=swiftshader"] : []),
    "--use-angle=swiftshader",
    "--use-webgpu-adapter=swiftshader",
    // Nothing outside this computer can be reached. insecure.test is this
    // computer at an address that the browser does not treat as secure.
    "--host-resolver-rules=MAP insecure.test 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
  ],
});
console.log(`${channel} ${browser.version()} on ${process.platform} ${release()} ${process.arch}, ${cpus()[0]?.model}`);

// Record every request in a new browser context, and every error on its page.
async function openContext(prepare) {
  const context = await browser.newContext({
    viewport: { width: 1000, height: 800 },
    deviceScaleFactor: 1,
  });
  const requests = [];
  const errors = [];
  context.on("request", (request) =>
    requests.push({ url: request.url(), method: request.method(), body: request.postDataBuffer() }),
  );
  const page = await context.newPage();
  // Playwright intercepts the file picker only while something listens for it.
  // With a listener that comes and goes, Chrome sometimes cancels the picker.
  page.on("filechooser", () => {});
  page.on("websocket", (socket) => requests.push({ url: socket.url(), method: "WebSocket" }));
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  if (prepare) await page.addInitScript(prepare);
  return { context, page, requests, errors };
}

function outsideRequests(requests, origin) {
  return requests.filter(
    ({ url, method, body }) =>
      !url.startsWith("data:") && (new URL(url).origin !== origin || method !== "GET" || body),
  );
}

async function screenshot(page, name) {
  return PNG.sync.read(await page.screenshot({ path: join(screenshots, `${name}.png`) }));
}

// How many pixels are within `limit` steps of `color`, their center, and the actual
// color at that center.
function find(image, color, limit = 1) {
  let count = 0;
  let x = 0;
  let y = 0;
  for (let i = 0; i < image.width * image.height; i++) {
    if (color.every((value, c) => Math.abs(image.data[i * 4 + c] - value) <= limit)) {
      count++;
      x += i % image.width;
      y += Math.floor(i / image.width);
    }
  }
  if (count === 0) return { count };
  x = Math.round(x / count);
  y = Math.round(y / count);
  const start = (y * image.width + x) * 4;
  return { count, x, y, actual: [...image.data.subarray(start, start + 3)] };
}

// `filmError` says whether the film data error must be on screen too.
async function expectColors(page, name, colors, filmError = false) {
  let image;
  let found;
  // The status text can change just before the new frame is on screen.
  for (let attempt = 0; attempt < 20; attempt++) {
    image = await screenshot(page, name);
    found = colors.map((color) => find(image, color));
    // Pixels at the patch edges are a mix of two colors.
    if (found.every(({ count }) => count >= PATCH * PATCH * 0.95)) {
      const errorShown = find(image, ERROR_FILL).count > 1000;
      assert.equal(errorShown, filmError, "wrong film data error on screen");
      break;
    }
    await page.waitForTimeout(250);
  }
  for (const [i, { count, actual }] of found.entries()) {
    console.log(`${name}: expected ${colors[i]}, screen ${actual ?? "nothing close"}, ${count} pixels`);
  }
  for (const { count } of found) {
    assert.ok(count >= PATCH * PATCH * 0.95 && count <= PATCH * PATCH * 1.05, "wrong patch size");
  }
  // Text can contain the same gray as a patch, so its pixels are not used to
  // find that patch. The first color is never in text. From there, check every
  // pixel of each patch except its 1-pixel edge.
  const left = found[0].x - PATCH / 2;
  const top = found[0].y - PATCH / 2;
  for (const [i, color] of colors.entries()) {
    const patchLeft = left + (i % 2) * PATCH;
    const patchTop = top + Math.floor(i / 2) * PATCH;
    for (let y = patchTop + 1; y < patchTop + PATCH - 1; y++) {
      for (let x = patchLeft + 1; x < patchLeft + PATCH - 1; x++) {
        const start = (y * image.width + x) * 4;
        const actual = [...image.data.subarray(start, start + 3)];
        assert.ok(
          color.every((value, c) => Math.abs(actual[c] - value) <= 1),
          `patch ${i + 1} is ${actual} at (${x}, ${y}), expected ${color}`,
        );
      }
    }
  }
}

// Where the photo is on screen. Film colors can have grain.
function findPhoto(image, expected) {
  const { count, x, y } = find(image, expected[0], 5);
  return count > (PATCH * PATCH) / 2 ? { left: x - PATCH / 2, top: y - PATCH / 2 } : null;
}

// The average color of each patch, without a quarter of it on each side, where
// colors can mix. The CPU engine's colors in COLORS use the same area.
function averages(image, { left, top }) {
  return [0, 1, 2, 3].map((i) => {
    const sum = [0, 0, 0];
    let count = 0;
    for (let y = PATCH / 4; y < PATCH - PATCH / 4; y++) {
      for (let x = PATCH / 4; x < PATCH - PATCH / 4; x++) {
        const row = top + Math.floor(i / 2) * PATCH + y;
        const start = (row * image.width + left + (i % 2) * PATCH + x) * 4;
        for (let c = 0; c < 3; c++) sum[c] += image.data[start + c];
        count++;
      }
    }
    return sum.map((value) => value / count);
  });
}

function largestDifference(a, b) {
  return Math.max(...a.flatMap((color, i) => color.map((value, c) => Math.abs(value - b[i][c]))));
}

// What the page says when the picture has these exposures.
const pictureAt = (ev, print = 1) =>
  `Picture at ${ev < 0 ? "" : "+"}${ev}.0 EV, print exposure ${print.toFixed(2)}:`;

// Wait for the film picture at these exposures, and check it against the CPU
// engine. Without `place`, this also finds out where the photo is.
async function expectFilm(page, name, colors, ev, place, print = 1) {
  const status = await filmStatus(page, pictureAt(ev, print));
  const expected = colors.film[`${ev} ${print}`];
  let image;
  let actual;
  let difference = Infinity;
  for (let attempt = 0; attempt < 20 && difference > FILM_LIMIT; attempt++) {
    if (attempt) await page.waitForTimeout(250);
    image = await screenshot(page, name);
    const found = place ?? findPhoto(image, expected);
    if (!found) continue;
    actual = averages(image, found);
    difference = largestDifference(actual, expected);
    if (difference <= FILM_LIMIT) place = found;
  }
  const round = (values) => JSON.stringify(values?.map((color) => color.map((v) => +v.toFixed(2))));
  console.log(`${name}: expected ${round(expected)}, screen ${round(actual)}, ${status}`);
  assert.ok(difference <= FILM_LIMIT, `the film colors are off by ${difference} steps`);
  assert.equal(find(image, ERROR_FILL).count, 0, "an error is on screen");
  console.log(`${name}: largest difference ${difference.toFixed(2)} steps`);
  return { image, place, actual };
}

// Both sliders are 300 pixels wide, and each end has room for half of the
// handle. x is the middle of the film slider, and the left end of the other.
const SLIDER = { x: 158, y: 50, perEv: 28.5 };
const RESET = { x: 384, y: 50 };
const PRINT_SLIDER = { x: 504, y: 50 };
const PRINT_RESET = { x: 880, y: 50 };

// The print exposure slider is logarithmic, from 0.1 to 5.
const printX = (value) =>
  PRINT_SLIDER.x + 7.5 + (285 * Math.log(value / 0.1)) / Math.log(5 / 0.1);

// Click on the slider, as a person does.
async function setExposure(page, ev) {
  await page.mouse.click(SLIDER.x + ev * SLIDER.perEv, SLIDER.y);
}

async function drag(page, from, to, y) {
  await page.mouse.move(from, y);
  await page.mouse.down();
  await page.mouse.move(to, y, { steps: 10 });
  await page.mouse.up();
}

function expectSamePicture(a, b, { left, top }) {
  for (let y = top; y < top + 2 * PATCH; y++) {
    const start = (y * a.image.width + left) * 4;
    const row = ({ image }) => image.data.subarray(start, start + 2 * PATCH * 4);
    assert.ok(row(a).equals(row(b)), "the picture after a reset is different");
  }
}

// Runs before the page. It records every way to read from the GPU, keeps the
// page's device, and counts how many times the page waits for the GPU at once.
function watchGpu() {
  if (!globalThis.GPUDevice) return;
  const watch = { readbacks: [], renders: 0, running: 0, mostRunning: 0, device: null };
  globalThis.gpuWatch = watch;
  const wrap = (type, name, before) => {
    const original = type.prototype[name];
    type.prototype[name] = function (...args) {
      before(...args);
      return original.apply(this, args);
    };
  };
  wrap(GPUBuffer, "mapAsync", (mode) => {
    if (mode & GPUMapMode.READ) watch.readbacks.push("mapAsync");
  });
  wrap(GPUDevice, "createBuffer", ({ usage }) => {
    if (usage & GPUBufferUsage.MAP_READ) watch.readbacks.push("createBuffer");
  });
  wrap(GPUCommandEncoder, "copyTextureToBuffer", () => {
    watch.readbacks.push("copyTextureToBuffer");
  });
  const requestDevice = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    watch.device = await requestDevice.apply(this, args);
    return watch.device;
  };
  const workDone = GPUQueue.prototype.onSubmittedWorkDone;
  GPUQueue.prototype.onSubmittedWorkDone = async function () {
    watch.renders++;
    watch.running++;
    watch.mostRunning = Math.max(watch.mostRunning, watch.running);
    await workDone.call(this);
    watch.running--;
  };
}

function probeGpu() {
  const probe = { webGpu: !!navigator.gpu, adapters: [], shaders: [] };
  globalThis.gpuProbe = probe;
  if (!probe.webGpu) return;
  const requestAdapter = GPU.prototype.requestAdapter;
  GPU.prototype.requestAdapter = async function (...args) {
    const adapter = await requestAdapter.apply(this, args);
    if (adapter) {
      const { vendor, architecture, description, isFallbackAdapter } = adapter.info;
      const limits = Object.fromEntries(
        Object.keys(GPUSupportedLimits.prototype).map((key) => [key, adapter.limits[key]]),
      );
      probe.adapters.push({ vendor, architecture, description, isFallbackAdapter, limits });
    }
    return adapter;
  };
  const createModule = GPUDevice.prototype.createShaderModule;
  GPUDevice.prototype.createShaderModule = function (descriptor) {
    const module = createModule.call(this, descriptor);
    probe.shaders.push(module.getCompilationInfo().then(({ messages }) => ({
      label: descriptor.label,
      messages: Array.from(messages, ({ type, message }) => ({ type, message })),
    }), (error) => ({ label: descriptor.label, error: String(error) })));
    return module;
  };
}

// Wait until the film has loaded or failed, and return what the page says.
async function filmStatus(page, text) {
  const status = page.locator("#film-status", { hasText: text });
  await status.waitFor({ state: "attached" });
  return status.textContent();
}

// Open a file as a person does, with the button and the browser's file picker.
async function openFile(page, name, bytes, status) {
  const path = join(files, name);
  writeFileSync(path, bytes);
  const picker = page.waitForEvent("filechooser");
  await page.mouse.click(50, 12);
  await (await picker).setFiles(path);
  await page.locator("#status", { hasText: status }).waitFor({ state: "attached" });
  return page.locator("#status").textContent();
}

function png(width, height, color) {
  const image = new PNG({ width, height });
  for (let i = 0; i < width * height; i++) {
    image.data.set([...color(i % width, Math.floor(i / width)), 255], i * 4);
  }
  return PNG.sync.write(image, { colorType: 2 });
}

// An uncompressed 16-bit RGB TIFF. `profile` is its ICC profile, if any.
function tiff(width, height, color, profile) {
  const tags = [
    [256, 4, 1, width],
    [257, 4, 1, height],
    [258, 3, 3, 0], // Bits per sample. The offset is set below.
    [259, 3, 1, 1], // No compression.
    [262, 3, 1, 2], // RGB.
    [273, 4, 1, 0], // Pixel data. The offset is set below.
    [277, 3, 1, 3],
    [278, 4, 1, height],
    [279, 4, 1, width * height * 6],
  ];
  if (profile) tags.push([34675, 7, profile.length, 0]);
  const bits = 8 + 2 + tags.length * 12 + 4;
  const profileStart = bits + 6;
  const pixels = profileStart + (profile?.length ?? 0);
  tags[2][3] = bits;
  tags[5][3] = pixels;
  if (profile) tags.at(-1)[3] = profileStart;

  const file = Buffer.alloc(pixels + width * height * 6);
  file.write("II");
  file.writeUInt16LE(42, 2);
  file.writeUInt32LE(8, 4);
  file.writeUInt16LE(tags.length, 8);
  for (const [i, [tag, type, count, value]] of tags.entries()) {
    const start = 10 + i * 12;
    file.writeUInt16LE(tag, start);
    file.writeUInt16LE(type, start + 2);
    file.writeUInt32LE(count, start + 4);
    file.writeUInt32LE(value, start + 8);
  }
  for (let c = 0; c < 3; c++) file.writeUInt16LE(16, bits + c * 2);
  profile?.copy(file, profileStart);
  for (let i = 0; i < width * height; i++) {
    const rgb = color(i % width, Math.floor(i / width));
    for (let c = 0; c < 3; c++) {
      file.writeUInt16LE(Math.round(rgb[c] * 65535), pixels + i * 6 + c * 2);
    }
  }
  return file;
}

// The linear ProPhoto RGB value of an 8-bit sRGB color. The page has its own
// conversion. These D50 matrices are from brucelindbloom.com.
function linearProPhoto(color) {
  const multiply = (matrix, v) => matrix.map((row) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
  const linear = color.map((value) => {
    const v = value / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  const xyz = multiply(
    [
      [0.4360747, 0.3850649, 0.1430804],
      [0.2225045, 0.7168786, 0.0606169],
      [0.0139322, 0.0971045, 0.7141733],
    ],
    linear,
  );
  return multiply(
    [
      [1.3459433, -0.2556075, -0.0511118],
      [-0.5445989, 1.5081673, 0.0205351],
      [0, 0, 1.2118128],
    ],
    xyz,
  );
}

const patches = (colors) => (x, y) => colors[Math.floor(x / PATCH) + 2 * Math.floor(y / PATCH)];
const pngPhoto = png(2 * PATCH, 2 * PATCH, patches(PNG_COLORS));
const proPhotoPatches = patches(TIFF_COLORS.map(linearProPhoto));
const tiffPhoto = tiff(2 * PATCH, 2 * PATCH, proPhotoPatches);

async function expectMessage(server, name, text, { host, prepare, check, allowedError } = {}) {
  const origin = address(server, host);
  const { context, page, requests, errors } = await openContext(prepare);
  await page.goto(origin);
  if (check) await check(page);
  await page.getByRole("alert").filter({ hasText: text }).waitFor();
  await screenshot(page, name);
  assert.deepEqual(outsideRequests(requests, origin), []);
  assert.deepEqual(errors.filter((error) => !allowedError?.test(error)), []);
  await context.close();
  console.log(`${name}: ok`);
}

// Check that a film data file that cannot be used is named in the error, and
// that photos still open, without the film look.
async function expectFilmError(name, server, file, reason, { fail, allowedErrors = [] } = {}) {
  const origin = address(server);
  const { context, page, requests, errors } = await openContext();
  if (fail) await page.route(`**/data/${file}`, (route) => route.abort("connectionfailed"));
  await page.goto(origin);
  const status = await filmStatus(page, "The film look is not available");
  console.log(`${name}: ${status}`);
  assert.ok(status.includes(file), "the error does not name the file");
  assert.match(status, reason);
  assert.match(status, /Reload the page/);
  const requestsAtStart = requests.length;
  await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  await expectColors(page, name, PNG_COLORS, true);
  await openFile(page, "colors.tif", tiffPhoto, "colors.tif: 256 × 256");
  await expectColors(page, `${name}-tiff`, TIFF_COLORS, true);
  assert.deepEqual(requests.slice(requestsAtStart), [], "opening a photo made a request");
  assert.deepEqual(outsideRequests(requests, origin), []);
  assert.equal(errors.length, allowedErrors.length, errors.join("\n"));
  for (const [i, allowed] of allowedErrors.entries()) assert.match(errors[i], allowed);
  await context.close();
}

// Change both sliders with only the keyboard. Nothing has the focus when the
// page opens, so Tab goes through the controls in order.
async function expectKeyboard(origin) {
  const { context, page } = await openContext();
  await page.goto(origin);
  await filmStatus(page, "Film ready");
  await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  await expectFilm(page, "keyboard-start", COLORS.png, 0);
  const press = async (key, times) => {
    for (let i = 0; i < times; i++) {
      await page.keyboard.press(key);
      // egui moves the focus once per frame.
      await page.waitForTimeout(100);
    }
  };
  // The film exposure slider comes after the button that opens photos.
  await press("Tab", 2);
  await press("ArrowRight", 10);
  await expectFilm(page, "keyboard-film", COLORS.png, 1);
  // Next are its value and its reset button, then the print exposure slider.
  await press("Tab", 3);
  await press("ArrowRight", 10);
  const status = await filmStatus(page, /Picture at \+1\.0 EV, print exposure 1\.[1-9]/);
  console.log(`Keyboard: ${status}`);
  await screenshot(page, "keyboard-print");

  // The value boxes also accept typed values.
  const selectAll = process.platform === "darwin" ? "Meta+a" : "Control+a";
  await page.mouse.click(324, SLIDER.y);
  await page.keyboard.press(selectAll);
  await page.keyboard.type("2");
  await page.keyboard.press("Enter");
  const typedFilm = await filmStatus(page, /Picture at \+2\.0 EV, print exposure 1\.[1-9]/);
  console.log(`Typed film exposure: ${typedFilm}`);
  await page.mouse.click(835, SLIDER.y);
  await page.keyboard.press(selectAll);
  await page.keyboard.type("2");
  await page.keyboard.press("Enter");
  const typedPrint = await filmStatus(page, /Picture at \+2\.0 EV, print exposure 2\.00/);
  console.log(`Typed print exposure: ${typedPrint}`);
  await screenshot(page, "typed-exposure");
  await context.close();
}

// Use the browser's normal WebGPU adapter selection and the production build.
// The runner may have no hardware adapter. Preserve the editor's exact reason.
async function probe() {
  const origin = address(normal);
  const { context, page, errors } = await openContext(probeGpu);
  try {
    await page.goto(origin);
    await page.waitForFunction(() => {
      const message = document.querySelector("#message");
      return message.hidden || !message.textContent.startsWith("Loading the editor");
    });
    const alert = page.getByRole("alert");
    if (await alert.isVisible()) {
      console.log(await alert.textContent());
      await screenshot(page, "startup-error");
      return;
    }
    console.log(await filmStatus(page, "Film ready"));
    await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
    await expectFilm(page, "film-png", COLORS.png, 0);
    const accessibility = await page.locator("body").ariaSnapshot();
    writeFileSync(join(screenshots, "accessibility.txt"), `${accessibility}\n`);
    console.log("Accessibility tree:", accessibility);
    await expectKeyboard(origin);
  } finally {
    const result = await page.evaluate(async () => ({
      ...globalThis.gpuProbe,
      shaders: await Promise.all(globalThis.gpuProbe.shaders),
    }));
    console.log(JSON.stringify({ ...result, errors }, null, 2));
    await context.close();
  }
}

// Serve a copy of the site after `change` has changed its data directory.
async function serveChanged(name, change) {
  const site = join(files, name);
  cpSync(siteDirectory(true), site, { recursive: true });
  change(join(site, "data"));
  const server = await serve(site, 0);
  changedServers.push(server);
  return server;
}
const changedServers = [];

async function test() {
  console.log(`Chrome ${browser.version()}`);

  // Every other check needs a real software adapter, so this one comes first.
  await expectMessage(normal, "software-gpu-refused", "software GPU", {
    check: async (page) => {
      const adapter = await page.evaluate(async () => {
        const adapter = await navigator.gpu?.requestAdapter({ powerPreference: "high-performance" });
        if (!adapter) return null;
        const { vendor, architecture, device, description, isFallbackAdapter } = adapter.info;
        return { vendor, architecture, device, description, isFallbackAdapter };
      });
      console.log("WebGPU adapter:", adapter);
      assert.ok(adapter, "Chrome has no WebGPU adapter");
    },
  });
  // A setting in the address must not allow a software GPU.
  const refused = await openContext();
  await refused.page.goto(`${address(normal)}/?software-gpu=1#software-gpu`);
  await refused.page.getByRole("alert").filter({ hasText: "software GPU" }).waitFor();
  await refused.context.close();

  await expectMessage(software, "no-webgpu", "needs WebGPU", {
    host: "insecure.test",
    // Chrome reports that it ignores this header at an address like this one.
    allowedError: /^The Cross-Origin-Opener-Policy header has been ignored/,
    check: async (page) => assert.equal(await page.evaluate(() => "gpu" in navigator), false),
  });
  await expectMessage(software, "no-adapter", "found no GPU", {
    prepare: () => {
      GPU.prototype.requestAdapter = async () => null;
    },
  });

  await expectMessage(software, "gpu-too-limited", "needs max_storage_buffer_binding_size", {
    prepare: () => {
      Object.defineProperty(GPUSupportedLimits.prototype, "maxStorageBufferBindingSize", {
        get: () => 65536,
      });
    },
  });

  // Check that a readback would be noticed.
  const readback = await openContext(watchGpu);
  await readback.page.goto(address(normal));
  const noticed = await readback.page.evaluate(async () => {
    const device = await (await navigator.gpu.requestAdapter()).requestDevice();
    const usage = GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST;
    await device.createBuffer({ size: 4, usage }).mapAsync(GPUMapMode.READ);
    return gpuWatch.readbacks;
  });
  assert.deepEqual(noticed, ["createBuffer", "mapAsync"]);
  await readback.context.close();

  // Check that a request to another site would be noticed.
  const control = await openContext();
  await control.page.setContent('<img src="http://other-site.test/image.png">');
  assert.equal(outsideRequests(control.requests, address(software)).length, 1);
  await control.context.close();

  const origin = address(software);
  const { context, page, requests, errors } = await openContext(watchGpu);
  await page.goto(origin);
  await page.getByText("Loading the editor").waitFor({ state: "hidden" });
  await page.locator("#status", { hasText: "Open a PNG or TIFF photo" }).waitFor({ state: "attached" });
  assert.equal(await page.evaluate(() => crossOriginIsolated), true);
  const film = await filmStatus(page, "Film ready");
  console.log(film);
  assert.match(film, /Gold 200.*Portra Endura/);
  const dataRequests = requests
    .map(({ url }) => new URL(url).pathname)
    .filter((path) => path.startsWith("/data/"));
  assert.deepEqual(dataRequests.sort(), dataFiles.map((name) => `/data/${name}`).sort());
  const requestsAtStart = requests.length;
  assert.ok(requestsAtStart > 0);

  await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  const first = await expectFilm(page, "film-png", COLORS.png, 0);
  const { place } = first;

  for (const ev of [1, -1]) {
    await setExposure(page, ev);
    await expectFilm(page, `film-png-${ev}`, COLORS.png, ev, place);
  }

  // Drag to the right end, and past it. Then, in the same drag, move quickly
  // between the ends, and stop at the left one.
  await page.mouse.move(SLIDER.x - SLIDER.perEv, SLIDER.y);
  await page.mouse.down();
  await page.mouse.move(SLIDER.x + 200, SLIDER.y, { steps: 10 });
  const bright = await expectFilm(page, "film-png-5", COLORS.png, 5, place);
  const rendersBefore = await page.evaluate(() => gpuWatch.renders);
  for (let i = 0; i < 5; i++) {
    await page.mouse.move(SLIDER.x + 100, SLIDER.y, { steps: 5 });
    await page.mouse.move(SLIDER.x - 200, SLIDER.y, { steps: 5 });
  }
  await page.mouse.up();
  const dark = await expectFilm(page, "film-png--5", COLORS.png, -5, place);
  await page.waitForTimeout(1000);
  // An older picture must not appear later.
  await expectFilm(page, "film-png--5-later", COLORS.png, -5, place);
  // The print corrects for the exposure, so gray hardly changes, but many other
  // values do. Each value that clearly changes must move in the same direction
  // as in the CPU engine.
  for (const [picture, ev] of [[bright, 5], [dark, -5]]) {
    let moved = 0;
    for (const [i, color] of COLORS.png.film[`${ev} 1`].entries()) {
      for (const [c, value] of color.entries()) {
        const change = value - COLORS.png.film["0 1"][i][c];
        if (Math.abs(change) < 5) continue;
        const shown = picture.actual[i][c] - first.actual[i][c];
        assert.equal(Math.sign(shown), Math.sign(change), `wrong direction at ${ev} EV`);
        moved++;
      }
    }
    console.log(`${moved} of 12 values clearly change at ${ev} EV, in the right direction`);
    assert.ok(moved >= 3);
  }

  await page.mouse.click(RESET.x, RESET.y);
  const reset = await expectFilm(page, "film-png-reset", COLORS.png, 0, place);
  expectSamePicture(reset, first, place);

  // Print exposure. The gray patch must get darker at 2 and lighter at 0.5, as
  // the page's help says.
  await drag(page, printX(1), printX(2), PRINT_SLIDER.y);
  const darker = await expectFilm(page, "film-png-print-2", COLORS.png, 0, place, 2);
  await drag(page, printX(2), printX(0.5), PRINT_SLIDER.y);
  const lighter = await expectFilm(page, "film-png-print-0.5", COLORS.png, 0, place, 0.5);
  const gray = ({ actual }) => actual[3].reduce((sum, value) => sum + value) / 3;
  const grays = [lighter, first, darker].map(gray);
  console.log(`Gray at print exposure 0.5, 1 and 2: ${grays.map((v) => v.toFixed(1)).join(", ")}`);
  assert.ok(grays[0] - grays[1] >= GRAY_CHANGE, "print exposure 0.5 is not clearly lighter");
  assert.ok(grays[1] - grays[2] >= GRAY_CHANGE, "print exposure 2 is not clearly darker");
  await page.mouse.click(PRINT_RESET.x, PRINT_RESET.y);
  const printReset = await expectFilm(page, "film-png-print-reset", COLORS.png, 0, place);
  expectSamePicture(printReset, first, place);

  // Change both, without waiting for a picture in between.
  await drag(page, SLIDER.x, SLIDER.x + 200, SLIDER.y);
  await drag(page, printX(1), printX(2), PRINT_SLIDER.y);
  await expectFilm(page, "film-png-both", COLORS.png, 5, place, 2);
  // Each button resets only its own slider.
  await page.mouse.click(RESET.x, RESET.y);
  await expectFilm(page, "film-png-film-reset", COLORS.png, 0, place, 2);
  await page.mouse.click(PRINT_RESET.x, PRINT_RESET.y);
  const bothReset = await expectFilm(page, "film-png-both-reset", COLORS.png, 0, place);
  expectSamePicture(bothReset, first, place);

  const { renders, mostRunning } = await page.evaluate(() => gpuWatch);
  console.log(`${renders - rendersBefore} pictures after the quick drag began`);
  assert.equal(mostRunning, 1, "more than one picture was being rendered");

  await openFile(page, "colors.tif", tiffPhoto, "colors.tif: 256 × 256");
  await expectFilm(page, "film-tiff", COLORS.tiff, 0);

  await expectKeyboard(origin);

  const accessibility = await page.locator("body").ariaSnapshot();
  writeFileSync(join(screenshots, "accessibility.txt"), `${accessibility}\n`);
  console.log(`Accessibility tree:\n${accessibility}`);

  const damaged = pngPhoto.subarray(0, pngPhoto.length / 2);
  console.log(await openFile(page, "damaged.png", damaged, "Could not open damaged.png"));
  let shown = false;
  for (let attempt = 0; attempt < 20 && !shown; attempt++) {
    const image = await screenshot(page, "damaged");
    const film = COLORS.png.film["0 1"].concat(COLORS.tiff.film["0 1"]);
    const colors = PNG_COLORS.concat(TIFF_COLORS, film);
    // Gray text has some pixels of the same colors, but a patch has far more.
    const photo = colors.some((color) => find(image, color).count > (PATCH * PATCH) / 10);
    shown = find(image, ERROR_FILL).count > 1000 && !photo;
    if (!shown) await page.waitForTimeout(250);
  }
  assert.ok(shown, "the error is not on screen, or an old photo still is");
  await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  await expectFilm(page, "film-png-after-error", COLORS.png, 0);

  console.log(await openFile(page, "photo.dng", tiffPhoto, "RAW photos are not supported yet"));
  const badProfile = tiff(2 * PATCH, 2 * PATCH, proPhotoPatches, Buffer.from("not a profile."));
  console.log(await openFile(page, "profile.tif", badProfile, "color profile could not be used"));
  await filmStatus(page, pictureAt(0));
  // The warning is above the photo, so the photo is lower.
  await expectFilm(page, "film-tiff-warning", COLORS.tiff, 0);

  // A scene with many colors and tones, from shadows to highlights.
  const scene = png(1600, 1250, (x, y) => {
    const tone = x / 1599;
    if (y > 1050) return [0, 0, 0].fill(Math.round(tone * 255));
    const hue = (Math.floor(y / 150) / 7) * 2 * Math.PI;
    const strength = 0.15 + 0.6 * (0.5 + 0.5 * Math.sin(x / 40));
    return [0, 1, 2].map((c) => {
      const color = 1 - strength * (0.5 - 0.5 * Math.cos(hue + (c * 2 * Math.PI) / 3));
      return Math.round(255 * color * (0.08 + 0.92 * tone));
    });
  });
  const opening = Date.now();
  console.log(await openFile(page, "scene.png", scene, "scene.png: 1600 × 1250"));
  console.log(await filmStatus(page, pictureAt(0)));
  console.log(`2 MP PNG, from choosing the file to the film picture: ${Date.now() - opening} ms`);
  await page.waitForTimeout(500);
  await screenshot(page, "scene-print-1");
  for (const print of [2, 0.5]) {
    const changing = Date.now();
    await page.mouse.click(printX(print), PRINT_SLIDER.y);
    console.log(await filmStatus(page, pictureAt(0, print)));
    console.log(`2 MP, from changing print exposure to the new picture: ${Date.now() - changing} ms`);
    await page.waitForTimeout(500);
    await screenshot(page, `scene-print-${print}`);
  }
  await page.setViewportSize({ width: 360, height: 640 });
  await page.waitForTimeout(1000);
  await screenshot(page, "small-window");
  await page.setViewportSize({ width: 1000, height: 800 });

  assert.deepEqual(await page.evaluate(() => gpuWatch.readbacks), [], "the page read from the GPU");

  assert.deepEqual(errors, []);
  assert.deepEqual(outsideRequests(requests, origin), []);
  assert.deepEqual(requests.slice(requestsAtStart), [], "opening and editing photos made a request");

  // Really lose the device.
  await page.evaluate(() => gpuWatch.device.destroy());
  await page.getByRole("alert").filter({ hasText: "lost its connection to the GPU" }).waitFor();
  await page.waitForTimeout(1000);
  const lost = await page.getByRole("alert").textContent();
  console.log(lost);
  assert.match(lost, /destroyed.*Reload the page/);
  const lostImage = await screenshot(page, "device-lost");
  // The message covers the editor. A photo would not be mostly this color.
  const background = find(lostImage, [27, 27, 27]).count;
  assert.ok(background > lostImage.width * lostImage.height * 0.9, "the editor is still shown");
  assert.deepEqual(outsideRequests(requests, origin), []);
  console.log("Errors after losing the device:", errors);
  await context.close();

  // Give the engine a shader that does not compile.
  const broken = await openContext(() => {
    const createShaderModule = GPUDevice.prototype.createShaderModule;
    GPUDevice.prototype.createShaderModule = function (descriptor) {
      const code = descriptor.code.includes("pack4x8unorm") ? "not a shader" : descriptor.code;
      return createShaderModule.call(this, { ...descriptor, code });
    };
  });
  await broken.page.goto(origin);
  await filmStatus(broken.page, "Film ready");
  await openFile(broken.page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  console.log(await filmStatus(broken.page, "Could not make the film picture"));
  await expectColors(broken.page, "render-failed", PNG_COLORS, true);

  // Open large photos here, because rendering them on a software GPU is slow.
  // These times are only printed. A CI computer is not a speed benchmark.
  const texture = (x, y) => [(x * 7 + y * 3) & 255, (x * y) & 255, (x ^ y) & 255];
  const large = png(4000, 3000, texture);
  console.log(await openFile(broken.page, "large.png", large, "large.png: 4000 × 3000"));
  const largeTiff = tiff(4000, 3000, (x, y) => texture(x, y).map((value) => value / 255));
  console.log(await openFile(broken.page, "large.tif", largeTiff, "large.tif: 4000 × 3000"));
  await screenshot(broken.page, "large");
  await broken.context.close();
  console.log(`Requests: ${requests.map(({ url }) => new URL(url).pathname).join(" ")}`);

  const filters = "filters/neutral_print_filters.json";
  const missing = await serveChanged("missing", (data) => rmSync(join(data, filters)));
  await expectFilmError("film-data-missing", missing, filters, /status 404/, {
    allowedErrors: [/^Failed to load resource: .*404/],
  });
  const lut = "luts/spectral_upsampling/irradiance_xy_tc.npy";
  const cutShort = await serveChanged("damaged", (data) => {
    const bytes = readFileSync(join(data, lut));
    writeFileSync(join(data, lut), bytes.subarray(0, bytes.length / 2));
  });
  await expectFilmError("film-data-damaged", cutShort, lut, /Could not prepare the film/);
  const profile = "profiles/kodak_gold_200.json";
  await expectFilmError("film-data-failed-download", software, profile, /Could not download/, {
    fail: true,
    allowedErrors: [/^Failed to load resource: net::ERR_CONNECTION_FAILED/],
  });
  console.log("All browser tests passed");
}

try {
  if (probing) {
    await probe();
  } else if (measuring) {
    await measure({
      browser,
      channel,
      origin: address(hardware ? normal : software),
      png,
      printX,
      printY: PRINT_SLIDER.y,
      hardware,
      save: (report) => {
        report.requestedGpu = hardware ? "hardware" : "software";
        const json = JSON.stringify(report, null, 2);
        writeFileSync(join(screenshots, "preview-timing.json"), `${json}\n`);
        console.log(json);
      },
    });
  } else {
    await test();
  }
} finally {
  await browser.close();
  normal.close();
  software.close();
  for (const server of changedServers) server.close();
  rmSync(files, { recursive: true });
}

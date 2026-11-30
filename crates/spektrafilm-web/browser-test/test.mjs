// Tests the built page in headless Chrome on a software WebGPU adapter.
//
// Build both versions of the page with web.mjs first. Screenshots are saved in
// target/web/screenshots.

import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright-core";
import { PNG } from "pngjs";

import { serve, siteDirectory } from "../web.mjs";

const PATCH = 128;
const ERROR_FILL = [110, 24, 24];
// Four sRGB colors per file, in reading order. The two files share no color, so
// a preview left over from the other file cannot pass.
const PNG_COLORS = [[200, 40, 60], [30, 160, 90], [64, 128, 192], [128, 128, 128]];
const TIFF_COLORS = [[180, 90, 50], [70, 150, 110], [90, 80, 170], [118, 118, 118]];

const screenshots = fileURLToPath(new URL("../../../target/web/screenshots", import.meta.url));
mkdirSync(screenshots, { recursive: true });
const files = mkdtempSync(join(tmpdir(), "spektrafilm-browser-test-"));

const normal = await serve(siteDirectory(false), 0);
const software = await serve(siteDirectory(true), 0);
const address = (server, host = "127.0.0.1") => `http://${host}:${server.address().port}`;

const browser = await chromium.launch({
  channel: "chrome",
  args: [
    // Together, these options give Chrome a software WebGPU adapter, and
    // screenshots include what it draws.
    "--enable-unsafe-webgpu",
    "--ignore-gpu-blocklist",
    "--enable-features=Vulkan",
    "--use-vulkan=swiftshader",
    "--use-angle=swiftshader",
    "--use-webgpu-adapter=swiftshader",
    // Nothing outside this computer can be reached. insecure.test is this
    // computer at an address that the browser does not treat as secure.
    "--host-resolver-rules=MAP insecure.test 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
  ],
});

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
  page.on("websocket", (socket) => requests.push({ url: socket.url(), method: "WebSocket" }));
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  await page.addInitScript(() => {
    window.log = [];
    for (const type of ["pointerdown", "pointerup"]) {
      addEventListener(type, (e) => log.push([type, Math.round(e.timeStamp), Math.round(performance.now()), e.target.id]), true);
    }
    addEventListener("click", (e) => log.push(["click", Math.round(performance.now()), e.target.id, navigator.userActivation.isActive]), true);
    addEventListener("cancel", (e) => log.push(["cancel", Math.round(performance.now()), e.target.id]), true);
  });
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

// How many pixels are within 1 step of `color`, their center, and the actual
// color at that center.
function find(image, color) {
  let count = 0;
  let x = 0;
  let y = 0;
  for (let i = 0; i < image.width * image.height; i++) {
    if (color.every((value, c) => Math.abs(image.data[i * 4 + c] - value) <= 1)) {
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

async function expectColors(page, name, colors) {
  let found;
  // The status text can change just before the new frame is on screen.
  for (let attempt = 0; attempt < 20; attempt++) {
    const image = await screenshot(page, name);
    found = colors.map((color) => find(image, color));
    // Pixels at the patch edges are a mix of two colors.
    if (found.every(({ count }) => count >= PATCH * PATCH * 0.95)) {
      assert.equal(find(image, ERROR_FILL).count, 0, "an error is on screen");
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
  const [a, b, c, d] = found;
  for (const [from, to, dx, dy] of [[a, b, PATCH, 0], [a, c, 0, PATCH], [a, d, PATCH, PATCH]]) {
    assert.ok(Math.abs(to.x - from.x - dx) <= 1, "wrong patch position");
    assert.ok(Math.abs(to.y - from.y - dy) <= 1, "wrong patch position");
  }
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

try {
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

  // Check that a request to another site would be noticed.
  const control = await openContext();
  await control.page.setContent('<img src="http://other-site.test/image.png">');
  assert.equal(outsideRequests(control.requests, address(software)).length, 1);
  await control.context.close();

  const origin = address(software);
  const { context, page, requests, errors } = await openContext();
  await page.goto(origin);
  await page.getByText("Loading the editor").waitFor({ state: "hidden" });
  await page.locator("#status", { hasText: "Open a PNG or TIFF photo" }).waitFor({ state: "attached" });
  assert.equal(await page.evaluate(() => crossOriginIsolated), true);
  const requestsAtStart = requests.length;
  assert.ok(requestsAtStart > 0);

  for (const persistent of [false, true]) {
    for (let i = 0; i < 10; i++) {
      const c = await openContext();
      let chosen = 0;
      if (persistent) c.page.on("filechooser", () => chosen++);
      await c.page.goto(origin);
      await c.page.locator("#status", { hasText: "Open a PNG or TIFF photo" }).waitFor({ state: "attached" });
      c.page.setDefaultTimeout(5000);
      let step = "png";
      try {
        await openFile(c.page, "colors.png", pngPhoto, "colors.png: 256 × 256");
        await expectColors(c.page, "png", PNG_COLORS);
        step = "tiff";
        await openFile(c.page, "colors.tif", tiffPhoto, "colors.tif: 256 × 256");
        await expectColors(c.page, "tiff", TIFF_COLORS);
        step = "damaged";
        await openFile(c.page, "damaged.png", pngPhoto.subarray(0, pngPhoto.length / 2), "Could not open damaged.png");
        step = "png again";
        await openFile(c.page, "colors.png", pngPhoto, "colors.png: 256 × 256");
        console.log("DIAG", persistent, i, "ok");
      } catch (error) {
        console.log("DIAG", persistent, i, "FAILED at", step, String(error).split("\n")[0], "chosen", chosen,
          "errors", JSON.stringify(c.errors), "log", JSON.stringify(await c.page.evaluate(() => log)),
          "status", await c.page.locator("#status").textContent(), "message", await c.page.locator("#message").getAttribute("hidden"));
      }
      await c.context.close();
    }
  }
  process.exit(1);
  await openFile(page, "colors.tif", tiffPhoto, "colors.tif: 256 × 256");
  await expectColors(page, "tiff", TIFF_COLORS);

  const damaged = pngPhoto.subarray(0, pngPhoto.length / 2);
  console.log(await openFile(page, "damaged.png", damaged, "Could not open damaged.png"));
  let shown = false;
  for (let attempt = 0; attempt < 20 && !shown; attempt++) {
    const image = await screenshot(page, "damaged");
    const photo = PNG_COLORS.concat(TIFF_COLORS).some((color) => find(image, color).count > PATCH);
    shown = find(image, ERROR_FILL).count > 1000 && !photo;
    if (!shown) await page.waitForTimeout(250);
  }
  assert.ok(shown, "the error is not on screen, or an old photo still is");
  await openFile(page, "colors.png", pngPhoto, "colors.png: 256 × 256");
  await expectColors(page, "png-after-error", PNG_COLORS);

  console.log(await openFile(page, "photo.dng", tiffPhoto, "RAW photos are not supported yet"));
  const badProfile = tiff(2 * PATCH, 2 * PATCH, proPhotoPatches, Buffer.from("not a profile."));
  console.log(await openFile(page, "profile.tif", badProfile, "color profile could not be used"));
  await expectColors(page, "tiff-warning", TIFF_COLORS);

  // These times are only printed. A CI computer is not a speed benchmark.
  const texture = (x, y) => [(x * 7 + y * 3) & 255, (x * y) & 255, (x ^ y) & 255];
  const large = png(4000, 3000, texture);
  console.log(await openFile(page, "large.png", large, "large.png: 4000 × 3000"));
  const largeTiff = tiff(4000, 3000, (x, y) => texture(x, y).map((value) => value / 255));
  console.log(await openFile(page, "large.tif", largeTiff, "large.tif: 4000 × 3000"));
  await screenshot(page, "large");

  assert.deepEqual(errors, []);
  assert.deepEqual(outsideRequests(requests, origin), []);
  assert.deepEqual(requests.slice(requestsAtStart), [], "opening photos made a request");
  await context.close();
  console.log(`Requests: ${requests.map(({ url }) => new URL(url).pathname).join(" ")}`);
  console.log("All browser tests passed");
} finally {
  await browser.close();
  normal.close();
  software.close();
  rmSync(files, { recursive: true });
}

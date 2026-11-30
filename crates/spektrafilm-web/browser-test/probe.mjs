import { createServer } from "node:http";
import { chromium } from "playwright-core";
import { PNG } from "pngjs";
const server = createServer((_, r) => r.setHeader("Content-Type", "text/html").end("<body style='margin:0'><canvas id=c width=200 height=200></canvas>"));
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const sets = {
  none: [],
  unsafe: ["--enable-unsafe-webgpu"],
  adapter: ["--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader"],
  vulkan: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-vulkan=swiftshader", "--use-webgpu-adapter=swiftshader"],
  angle: ["--enable-unsafe-webgpu", "--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--use-webgpu-adapter=swiftshader"],
  angleVulkan: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-vulkan=swiftshader", "--use-angle=swiftshader", "--use-webgpu-adapter=swiftshader", "--ignore-gpu-blocklist"],
};
for (const [name, args] of Object.entries(sets)) {
  let browser;
  try {
    browser = await chromium.launch({ channel: "chrome", args, timeout: 20000 });
    const page = await browser.newPage({ viewport: { width: 200, height: 200 } });
    page.setDefaultTimeout(10000);
    await page.goto("http://127.0.0.1:" + server.address().port);
    const result = await Promise.race([page.evaluate(async () => {
      if (!navigator.gpu) return "no navigator.gpu";
      const a = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
      if (!a) return "no adapter";
      const i = a.info;
      const info = [i.vendor, i.architecture, i.device, i.description, i.isFallbackAdapter, a.isFallbackAdapter].join("|");
      const d = await a.requestDevice();
      const c = document.getElementById("c").getContext("webgpu");
      c.configure({ device: d, format: navigator.gpu.getPreferredCanvasFormat() });
      const e = d.createCommandEncoder();
      e.beginRenderPass({ colorAttachments: [{ view: c.getCurrentTexture().createView(), loadOp: "clear", storeOp: "store", clearValue: [200 / 255, 40 / 255, 60 / 255, 1] }] }).end();
      d.queue.submit([e.finish()]);
      await d.queue.onSubmittedWorkDone();
      return info;
    }), new Promise((r) => setTimeout(() => r("timed out"), 15000))]);
    await page.waitForTimeout(500);
    const image = PNG.sync.read(await page.screenshot());
    const at = (100 * 200 + 100) * 4;
    console.log("PROBE", browser.version(), name, JSON.stringify(result), "pixel", [...image.data.subarray(at, at + 3)].join(","));
  } catch (error) {
    console.log("PROBE", name, "error", String(error).split("\n")[0]);
  } finally {
    await browser?.close().catch(() => {});
  }
}
server.close();

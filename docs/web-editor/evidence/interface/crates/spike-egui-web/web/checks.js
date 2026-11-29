"use strict";
(() => {
  const publish = (v) => window.hwSet?.("checks", v);
  const $ = (id) => document.getElementById(id);
  const KEY = [
    "maxComputeInvocationsPerWorkgroup", "maxComputeWorkgroupSizeX", "maxStorageBuffersPerShaderStage",
    "maxStorageBufferBindingSize", "maxBufferSize",
  ];
  // The limits raised by WgpuBackend::new (crates/spektrafilm-gpu/src/wgpu_backend.rs:122-143).
  // It leaves the rest at wgpu's defaults, which equal the WebGPU defaults.
  const RAISED = [
    "maxStorageBufferBindingSize", "maxBufferSize", "maxComputeWorkgroupsPerDimension", "maxBindGroups",
    "maxComputeInvocationsPerWorkgroup", "maxComputeWorkgroupSizeX", "maxComputeWorkgroupSizeY",
    "maxComputeWorkgroupSizeZ",
  ];
  const TIMEOUT_MS = 60000;

  function props(obj) {
    const out = {};
    if (!obj) return out;
    for (const key in obj) {
      const v = obj[key];
      if (["string", "number", "boolean"].includes(typeof v)) out[key] = v;
    }
    return out;
  }
  function describeAdapter(adapter) {
    return {
      info: props(adapter.info),
      isFallbackAdapter_on_info: adapter.info?.isFallbackAdapter ?? "not exposed",
      isFallbackAdapter_on_adapter: adapter.isFallbackAdapter ?? "not exposed",
    };
  }
  const errText = (e) => [e?.name, e?.reason && "reason=" + e.reason, e?.message ?? String(e)].filter(Boolean).join(": ");
  const status = (text, cls = "") => {
    $("checks-status").textContent = text;
    $("checks-status").className = "status " + cls;
  };
  function row(body, cells, cls = "") {
    const tr = document.createElement("tr");
    tr.className = cls;
    for (const c of cells) {
      const td = document.createElement("td");
      td.textContent = String(c);
      tr.append(td);
    }
    $(body).append(tr);
  }
  function limited(promise, what) {
    let timer;
    const timeout = new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error(what + " did not finish in " + TIMEOUT_MS + " ms")), TIMEOUT_MS);
    });
    return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
  }
  async function get(path) {
    const r = await fetch(new URL(path, document.baseURI));
    if (!r.ok) throw new Error(path + ": HTTP " + r.status);
    return r;
  }

  async function checkShader(device, entry, lost) {
    const out = { name: entry.name, pass: false, sha256: entry.sha256, sha256_matches: false, compilation: [], errors: [] };
    const filters = ["validation", "internal", "out-of-memory"];
    let pushed = 0;
    const guard = (p, what) => limited(Promise.race([p, lost.then((i) => {
      throw new Error("device lost (" + i.reason + "): " + i.message);
    })]), what);
    try {
      const bytes = await (await get("./" + entry.path)).arrayBuffer();
      const digest = [...new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))]
        .map((b) => b.toString(16).padStart(2, "0")).join("");
      out.sha256_matches = digest === entry.sha256;
      if (!out.sha256_matches) throw new Error("file differs from the manifest: got sha256 " + digest);
      const code = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
      for (const f of filters) {
        device.pushErrorScope(f);
        pushed++;
      }
      const module = device.createShaderModule({ label: entry.name, code });
      const info = await guard(module.getCompilationInfo(), "getCompilationInfo");
      out.compilation = info.messages.map((m) => ({ type: m.type, line: m.lineNum, column: m.linePos, message: m.message }));
      try {
        await guard(device.createComputePipelineAsync({
          label: entry.name, layout: "auto", compute: { module, entryPoint: "main" },
        }), "createComputePipelineAsync");
        out.pipeline_created = true;
      } catch (e) {
        out.pipeline_created = false;
        out.errors.push("pipeline: " + errText(e));
      }
    } catch (e) {
      out.errors.push(errText(e));
    }
    while (pushed > 0) {
      const filter = filters[--pushed];
      try {
        const e = await guard(device.popErrorScope(), "popErrorScope");
        if (e) out.errors.push(filter + " scope: " + e.message);
      } catch (e) {
        out.errors.push("popErrorScope: " + errText(e));
      }
    }
    out.pass = out.pipeline_created === true && out.sha256_matches && out.errors.length === 0 &&
      !out.compilation.some((m) => m.type === "error");
    return out;
  }

  async function main() {
    const r = {
      state: "running",
      user_agent: navigator.userAgent,
      secure_context: window.isSecureContext,
      navigator_gpu: !!navigator.gpu,
      device_pixel_ratio: window.devicePixelRatio,
      display_p3_screen: matchMedia("(color-gamut: p3)").matches,
      shaders: [],
      uncaptured_errors: [],
    };
    const stop = (why) => {
      r.state = "failed";
      r.failure = why;
      status("FAILED: " + why, "fail");
      publish(r);
    };
    const environment = "User agent: " + r.user_agent + "\nSecure context: " + r.secure_context + "\nnavigator.gpu: " + r.navigator_gpu;
    publish(r);
    status(environment + "\nChecking...");
    try {
      if (!r.secure_context) return stop("this page is not a secure context. Use HTTPS or localhost.\n" + environment);
      if (!navigator.gpu) return stop("navigator.gpu is missing, so this browser does not offer WebGPU here.\n" + environment);
      const adapter = await limited(navigator.gpu.requestAdapter({ powerPreference: "high-performance" }), "requestAdapter");
      if (!adapter) return stop("requestAdapter returned null.\n" + environment);
      r.adapter = describeAdapter(adapter);
      r.adapter.features = [...adapter.features].sort();
      r.adapter.limits = props(adapter.limits);
      const missing = RAISED.filter((k) => typeof adapter.limits[k] !== "number");
      r.requested_limits = {};
      for (const k of RAISED) {
        if (missing.includes(k)) continue;
        r.requested_limits[k] = k === "maxBindGroups" ? Math.max(adapter.limits[k], 4) : adapter.limits[k];
      }
      r.request_note = "Desktop also uses MAPPABLE_PRIMARY_BUFFERS on integrated GPUs. WebGPU has no equivalent.";
      publish(r);
      const adapterText = environment + "\nAdapter: " + JSON.stringify(r.adapter.info) +
        "\nFallback flag: info=" + r.adapter.isFallbackAdapter_on_info + ", adapter=" + r.adapter.isFallbackAdapter_on_adapter +
        "\nFeatures: " + r.adapter.features.join(", ") +
        "\nAll adapter limits are in the JSON below.";
      status(adapterText + "\nRequesting the device...");
      if (missing.length) {
        for (const k of KEY) row("limits", [k, adapter.limits[k] ?? "missing", "not requested"]);
        return stop("the adapter does not expose: " + missing.join(", ") + "\n" + adapterText);
      }

      let device;
      try {
        device = await limited(
          adapter.requestDevice({ label: "spektrafilm plain JS check", requiredLimits: r.requested_limits }), "requestDevice");
      } catch (e) {
        for (const k of KEY) row("limits", [k, adapter.limits[k], "device request failed"], "fail");
        return stop("requestDevice with the engine's limits: " + errText(e) + "\nNo shader was tested.\n" + adapterText);
      }
      r.device = { limits: props(device.limits), features: [...device.features].sort() };
      const lost = device.lost;
      lost.then((i) => {
        r.device_lost = { reason: i.reason, message: i.message };
        publish(r);
      });
      device.addEventListener("uncapturederror", (e) => {
        if (r.uncaptured_errors.length < 20) r.uncaptured_errors.push(e.error.message);
        publish(r);
      });
      for (const k of KEY) row("limits", [k, adapter.limits[k], device.limits[k]]);

      const manifest = await (await get("./manifest.json")).json();
      r.source_commit = manifest.source_commit;
      r.build_commit = manifest.build_commit;
      for (const entry of manifest.shaders) {
        status(adapterText + "\nChecking shader " + (r.shaders.length + 1) + " of " + manifest.shaders.length + ": " + entry.name);
        const s = await checkShader(device, entry, lost);
        r.shaders.push(s);
        const messages = [...s.errors, ...s.compilation.map((m) => m.type + " " + m.line + ":" + m.column + " " + m.message)];
        row("shaders", [s.name, s.pass ? "PASS" : "FAIL", messages.join("\n") || "none"], s.pass ? "pass" : "fail");
        publish(r);
        if (r.device_lost) return stop("the device was lost after " + r.shaders.length + " shaders; the rest were not tested. " + JSON.stringify(r.device_lost) + "\n" + adapterText);
      }
      const passed = r.shaders.filter((s) => s.pass).length;
      r.state = "done";
      r.summary = passed + " of " + manifest.shaders.length + " shaders passed";
      const ok = passed === manifest.shaders.length && r.uncaptured_errors.length === 0;
      status(r.summary + (r.uncaptured_errors.length ? "\nUncaptured errors: " + r.uncaptured_errors.join(" | ") : "") + "\n" + adapterText, ok ? "pass" : "fail");
      publish(r);
    } catch (e) {
      stop(errText(e) + "\n" + environment);
    }
  }
  main();
})();

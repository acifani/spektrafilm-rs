// Builds the browser editor and serves it on this computer.
//
//   node crates/spektrafilm-web/web.mjs                 build, then serve
//   node crates/spektrafilm-web/web.mjs build           build only
//
// The output is in target/web/site. With --software-gpu it is in
// target/web/software-gpu instead. That build is only for browser tests,
// because it also runs on a software GPU.

import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, gzipSync } from "node:zlib";

const crate = fileURLToPath(new URL(".", import.meta.url));
const root = join(crate, "../..");
const target = "wasm32-unknown-unknown";

// The film data files that the page downloads, as listed in src/film.rs.
export const dataFiles = [
  "profiles/kodak_gold_200.json",
  "profiles/kodak_portra_endura.json",
  "filters/neutral_print_filters.json",
  "luts/spectral_upsampling/irradiance_xy_tc.npy",
];

export function siteDirectory(softwareGpu) {
  return join(root, "target/web", softwareGpu ? "software-gpu" : "site");
}

function run(command, args) {
  execFileSync(command, args, { cwd: root, stdio: "inherit" });
}

// The command must have the same version as the wasm-bindgen crate.
function wasmBindgen() {
  const lock = readFileSync(join(root, "Cargo.lock"), "utf8");
  const version = lock.match(/name = "wasm-bindgen"\r?\nversion = "(.+)"/)[1];
  const tools = join(root, "target/web-tools");
  const installed = join(tools, "bin", "wasm-bindgen");
  for (const command of ["wasm-bindgen", installed]) {
    try {
      const output = execFileSync(command, ["--version"], { encoding: "utf8" });
      if (output.trim() === `wasm-bindgen ${version}`) return command;
    } catch {
      // Not installed here.
    }
  }
  run("cargo", ["install", "--locked", "--root", tools, "wasm-bindgen-cli", "--version", version]);
  return installed;
}

function build(softwareGpu) {
  const features = softwareGpu ? ["--features", "software-gpu"] : [];
  run("cargo", ["build", "--locked", "--release", "--target", target, "-p", "spektrafilm-web", ...features]);

  const site = siteDirectory(softwareGpu);
  rmSync(site, { recursive: true, force: true });
  mkdirSync(site, { recursive: true });
  for (const name of ["index.html", "start.js", "style.css"]) {
    cpSync(join(crate, "web", name), join(site, name));
  }
  for (const name of dataFiles) {
    mkdirSync(dirname(join(site, "data", name)), { recursive: true });
    cpSync(join(root, "data", name), join(site, "data", name));
  }
  const wasm = join(root, "target", target, "release/spektrafilm-web.wasm");
  run(wasmBindgen(), ["--target", "web", "--no-typescript", "--out-dir", site, wasm]);
  if (!softwareGpu) printSizes(site);
}

function printSizes(site) {
  const totals = {
    "Total without film data": { size: 0, gzip: 0, brotli: 0 },
    "Film data total": { size: 0, gzip: 0, brotli: 0 },
  };
  const print = (name, { size, gzip, brotli }) =>
    console.log(`${name}: ${size} bytes, ${gzip} with gzip, ${brotli} with Brotli`);
  for (const entry of readdirSync(site, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue;
    const path = join(entry.parentPath, entry.name);
    const name = relative(site, path);
    const bytes = readFileSync(path);
    const sizes = {
      size: bytes.length,
      gzip: gzipSync(bytes, { level: 9 }).length,
      brotli: brotliCompressSync(bytes).length,
    };
    const isData = name.startsWith(`data${sep}`);
    const total = totals[isData ? "Film data total" : "Total without film data"];
    for (const key in total) total[key] += sizes[key];
    print(name, sizes);
  }
  for (const name in totals) print(name, totals[name]);
}

const types = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json",
  ".wasm": "application/wasm",
};

// Serve `site` to this computer only. Port 0 picks a free port.
export function serve(site, port) {
  const server = createServer((request, response) => {
    // Multithreaded WebAssembly needs the first two headers.
    response.setHeader("Cross-Origin-Opener-Policy", "same-origin");
    response.setHeader("Cross-Origin-Embedder-Policy", "require-corp");
    response.setHeader("X-Content-Type-Options", "nosniff");
    response.setHeader("Cache-Control", "no-cache");
    if (request.method !== "GET" && request.method !== "HEAD") {
      response.writeHead(405).end();
      return;
    }
    try {
      const { pathname } = new URL(request.url, "http://localhost");
      const path = join(site, pathname === "/" ? "index.html" : decodeURIComponent(pathname));
      if (!path.startsWith(site + sep)) throw new Error("outside the site");
      const body = readFileSync(path);
      response.setHeader("Content-Type", types[extname(path)] ?? "application/octet-stream");
      response.writeHead(200).end(request.method === "HEAD" ? undefined : body);
    } catch {
      response.writeHead(404).end();
    }
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => resolve(server));
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const softwareGpu = args.includes("--software-gpu");
  build(softwareGpu);
  if (!args.includes("build")) {
    const server = await serve(siteDirectory(softwareGpu), 8080);
    console.log(`Open http://localhost:${server.address().port}/`);
  }
}

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const SOURCE = "9dd59b0";
const WGSL = "crates/spektrafilm-shaders/wgsl";
const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../..");
const out = join(repo, "target/hw-check");
const bindgen = resolve(process.argv[2]);
const git = (...args) => execFileSync("git", ["-C", repo, ...args], { maxBuffer: 1 << 24 });
const gitText = (...args) => git(...args).toString().trim();
const sha256 = (b) => createHash("sha256").update(b).digest("hex");
const blobId = (b) => createHash("sha1").update("blob " + b.length + "\0").update(b).digest("hex");
const assert = (ok, message) => {
  if (!ok) throw new Error(message);
};

assert(gitText("status", "--porcelain") === "", "worktree has uncommitted changes");
rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "shaders"), { recursive: true });
mkdirSync(join(out, "egui"));
for (const f of ["index.html", "style.css", "results.js", "checks.js", "egui-host.js"]) {
  cpSync(join(here, "../web", f), join(out, f));
}
for (const f of ["spike-egui-web.js", "spike-egui-web_bg.wasm"]) cpSync(join(bindgen, f), join(out, "egui", f));

const shaders = gitText("ls-tree", SOURCE, WGSL + "/").split("\n").map((line) => {
  const [, , blob, path] = line.split(/\s+/);
  const name = path.slice(WGSL.length + 1);
  const bytes = git("show", SOURCE + ":" + path);
  writeFileSync(join(out, "shaders", name), bytes);
  const written = readFileSync(join(out, "shaders", name));
  assert(blobId(written) === blob, name + ": blob id differs from git");
  return { name, path: "shaders/" + name, git_blob: blob, sha256: sha256(written) };
});
writeFileSync(join(out, "manifest.json"), JSON.stringify({
  source_commit: gitText("rev-parse", SOURCE), build_commit: gitText("rev-parse", "HEAD"), shaders,
}, null, 2) + "\n");

const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(d, e.name)) : [join(d, e.name)]));
const files = walk(out);
for (const f of files.filter((f) => f.endsWith(".js"))) {
  execFileSync(process.execPath, ["--check", f.endsWith("results.js") || f.endsWith("checks.js") ? f : "--input-type=module"],
    f.endsWith("results.js") || f.endsWith("checks.js") ? {} : { input: readFileSync(f) });
}
const html = readFileSync(join(out, "index.html"), "utf8");
const links = [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1]).filter((l) => l !== "data:,");
const imports = ["egui/spike-egui-web.js", "egui/spike-egui-web_bg.wasm", "manifest.json", ...shaders.map((s) => s.path)];
for (const l of links) assert(l.startsWith("./"), "link is not relative: " + l);
for (const l of [...links, ...imports]) assert(existsSync(join(out, l)), "missing file: " + l);
const ids = new Set([...html.matchAll(/id="([^"]+)"/g)].map((m) => m[1]));
for (const f of ["results.js", "checks.js", "egui-host.js"]) {
  for (const m of readFileSync(join(out, f), "utf8").matchAll(/\$\("([^"]+)"\)/g)) assert(ids.has(m[1]), f + ": no element #" + m[1]);
}
const network = [];
for (const f of files.filter((f) => /\.(js|html|css)$/.test(f))) {
  readFileSync(f, "utf8").split("\n").forEach((line, i) => {
    if (/https?:\/\/|wss?:\/\/|\bfetch\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon|importScripts|@import/.test(line)) {
      network.push(relative(out, f) + ":" + (i + 1) + " " + line.trim().slice(0, 160));
    }
  });
}
const wasm = readFileSync(join(out, "egui/spike-egui-web_bg.wasm"));
assert(WebAssembly.validate(wasm), "wasm does not validate");
const privateStrings = files.filter((f) => readFileSync(f).includes("/home/"));
console.log(JSON.stringify({
  shaders_matching_git: shaders.length,
  js_syntax_checked: files.filter((f) => f.endsWith(".js")).length,
  relative_links_found: links.length + imports.length,
  wasm_bytes: wasm.length,
  wasm_gzip9_bytes: gzipSync(wasm, { level: 9 }).length,
  possible_network_lines: network,
  files_containing_home_paths: privateStrings.map((f) => relative(out, f)),
  files: files.map((f) => relative(out, f) + " " + statSync(f).size),
}, null, 1));

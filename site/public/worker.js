// Runs rosfix.wasm (the real rosfix CLI, built for wasm32-wasip1) on files held in
// memory. Nothing leaves the browser: the files are mounted at /ws in an in-memory
// file system and rosfix's JSON report is posted back to the page.
import { WASI, File, Directory, PreopenDirectory, OpenFile, ConsoleStdout } from './vendor/browser_wasi_shim/index.js';

let module;
async function load() {
  if (!module) {
    const url = new URL('rosfix.wasm', import.meta.url);
    module = WebAssembly.compileStreaming(fetch(url)).catch(async () => {
      const r = await fetch(url);
      if (!r.ok) throw new Error(`could not load rosfix.wasm (${r.status})`);
      return WebAssembly.compile(await r.arrayBuffer());
    });
  }
  return module;
}

function tree(files) {
  const enc = new TextEncoder();
  const root = new Map();
  for (const { path, text } of files) {
    const parts = path.split('/').filter((p) => p && p !== '.' && p !== '..');
    if (parts.length === 0) continue;
    let dir = root;
    for (const p of parts.slice(0, -1)) {
      let d = dir.get(p);
      if (!(d instanceof Directory)) {
        d = new Directory(new Map());
        dir.set(p, d);
      }
      dir = d.contents;
    }
    dir.set(parts[parts.length - 1], new File(enc.encode(text)));
  }
  return root;
}

async function run({ files, args }) {
  const mod = await load();
  let stdout = '';
  let stderr = '';
  const dec = new TextDecoder();
  const fds = [
    new OpenFile(new File([])),
    new ConsoleStdout((b) => (stdout += dec.decode(b, { stream: true }))),
    new ConsoleStdout((b) => (stderr += dec.decode(b, { stream: true }))),
    new PreopenDirectory('/ws', tree(files)),
  ];
  const wasi = new WASI(['rosfix', ...args], ['NO_COLOR=1'], fds, { debug: false });
  const inst = await WebAssembly.instantiate(mod, { wasi_snapshot_preview1: wasi.wasiImport });
  const t = performance.now();
  let code;
  try {
    code = wasi.start(inst);
  } catch (e) {
    code = -1;
    stderr += `\nrosfix stopped: ${e && e.message ? e.message : e}`;
  }
  return { code, stdout, stderr, ms: Math.round(performance.now() - t) };
}

self.onmessage = async (e) => {
  const { id, req } = e.data;
  let res;
  try {
    res = await run(JSON.parse(req));
  } catch (err) {
    res = { code: -1, stdout: '', stderr: String(err && err.message ? err.message : err), ms: 0 };
  }
  self.postMessage({ id, res: JSON.stringify(res) });
};

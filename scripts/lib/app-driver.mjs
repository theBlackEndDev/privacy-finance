// Builds the docs copy of the app, starts it on an empty database and drives it
// over WebDriver. Shared by docs-screenshots.mjs and site-screenshots.mjs.
//
// The docs copy has its own app identifier, so it has its own database. Your real
// data is never opened. macOS only.
import { spawn, execFileSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const IDENTIFIER = 'com.privacyfinance.docs';
export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../..');
const TARGET = join(ROOT, 'src-tauri/target/docs');
const DATA = join(homedir(), 'Library/Application Support', IDENTIFIER);
const DRIVER = 'http://127.0.0.1:4445';

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function call(method, path, body) {
  const res = await fetch(DRIVER + path, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body && JSON.stringify(body),
  });
  const { value } = await res.json();
  if (value?.error) throw new Error(`${path}: ${value.message}`);
  return value;
}

const portOpen = () => fetch(`${DRIVER}/status`).then(() => true, () => false);

/** Builds the docs copy of the app, unless run with --skip-build. */
export function buildApp() {
  if (process.argv.includes('--skip-build')) return;
  execFileSync('npx', [
    'tauri', 'build', '--debug', '--no-bundle', '--features', 'e2e',
    '--config', JSON.stringify({ identifier: IDENTIFIER }),
  ], { cwd: ROOT, stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: TARGET } });
}

/** Starts the docs copy on an empty database. Call `kill()` when done. */
export async function startApp() {
  if (await portOpen()) throw new Error('Port 4445 is in use. Close the other test copy of the app first.');
  rmSync(DATA, { recursive: true, force: true });
  const app = spawn(join(TARGET, 'debug/privacy-finance'), { stdio: 'ignore' });
  const kill = () => app.kill();

  let session;
  try {
    for (let i = 0; !(await portOpen()); i++) {
      if (i > 60) throw new Error('The app did not start.');
      await sleep(500);
    }
    await sleep(2000);
    session = `/session/${(await call('POST', '/session', { capabilities: { alwaysMatch: {} } })).sessionId}`;
  } catch (e) {
    kill();
    throw e;
  }

  /** Runs code in the app. `find` accepts a CSS selector, or "text=Label" for a button or label. */
  async function run(body, ...args) {
    const script = `const done = arguments[arguments.length - 1], args = arguments[0];
      const visible = (e) => e.getClientRects().length > 0;
      const find = (s) => {
        if (!s.startsWith('text=')) return document.querySelector(s);
        const all = [...document.querySelectorAll('button, label, [role=option], h2')].filter(visible);
        const t = s.slice(5);
        return all.filter((e) => e.textContent.trim() === t).pop() ?? all.filter((e) => e.textContent.includes(t)).pop();
      };
      const need = async (s) => {
        for (let i = 0; i < 50; i++) { const e = find(s); if (e) return e; await new Promise((r) => setTimeout(r, 100)); }
        throw new Error('Not found: ' + s);
      };
      (async () => { ${body} })().then((v) => done({ ok: v ?? null }), (e) => done({ err: String(e && e.message || e) }));`;
    const out = await call('POST', `${session}/execute/async`, { script, args: [args] });
    if (out.err) throw new Error(out.err);
    return out.ok;
  }

  const click = async (s) => { await run('(await need(args[0])).click()', s); await sleep(500); };
  const fill = (s, value) => run(`const e = await need(args[0]);
    const proto = e.tagName === 'SELECT' ? HTMLSelectElement : HTMLInputElement;
    const v = e.tagName === 'SELECT' ? [...e.options].find((o) => o.text.trim().startsWith(args[1]))?.value : args[1];
    if (v === undefined) throw new Error('No option ' + args[1]);
    Object.getOwnPropertyDescriptor(proto.prototype, 'value').set.call(e, v);
    e.dispatchEvent(new Event(e.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true }));
    e.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));`, s, value);
  const text = (s) => run('return (await need(args[0])).innerText', s);
  const includes = async (s, expected) => {
    for (let i = 0; i < 20; i++) {
      if ((await text(s)).includes(expected)) return;
      await sleep(150);
    }
    assert.fail(`Expected "${expected}" in ${s}, got:\n${await text(s)}`);
  };

  // The test window is often hidden behind others, where animations stall, and the
  // real mouse may rest on it. Turn off both, so pictures come out the same.
  const steady = () => run(`const s = document.createElement('style');
    s.textContent = '* { transition: none !important; animation: none !important; pointer-events: none !important; }';
    document.head.append(s);
    window.requestAnimationFrame = (f) => setTimeout(() => f(performance.now()), 16);
    window.cancelAnimationFrame = clearTimeout;`);

  /** Sizes the window so the page is `width` x `height` CSS pixels. WebDriver counts screen pixels. */
  async function setPageSize(width, height) {
    const [w, h, scale] = await run('return [innerWidth, innerHeight, devicePixelRatio]');
    const rect = await call('GET', `${session}/window/rect`);
    await call('POST', `${session}/window/rect`, {
      width: rect.width + (width - w) * scale, height: rect.height + (height - h) * scale,
    });
    await sleep(1000);
    return run('return [innerWidth, innerHeight, devicePixelRatio]');
  }

  /** The window as PNG bytes. */
  const screenshot = async () => Buffer.from(await call('GET', `${session}/screenshot`), 'base64');

  return { run, click, fill, text, includes, steady, setPageSize, screenshot, kill };
}

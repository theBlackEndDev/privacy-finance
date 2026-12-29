// Takes every screenshot in docs/guide by following the guide's steps in the real app.
//
//   npm run docs:screenshots            build the docs copy of the app, then take screenshots
//   npm run docs:screenshots -- --skip-build
//
// The docs copy has its own app identifier, so it has its own database. Your real
// data is never opened. macOS only (it crops pictures with sips).
import { spawn, execFileSync } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const IDENTIFIER = 'com.privacyfinance.docs';
const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const IMAGES = join(ROOT, 'docs/guide/images');
const TARGET = join(ROOT, 'src-tauri/target/docs');
const DATA = join(homedir(), 'Library/Application Support', IDENTIFIER);
const DRIVER = 'http://127.0.0.1:4445';
const TODAY = '2027-01-15T10:00:00';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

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

if (!process.argv.includes('--skip-build')) {
  execFileSync('npx', [
    'tauri', 'build', '--debug', '--no-bundle', '--features', 'e2e',
    '--config', JSON.stringify({ identifier: IDENTIFIER }),
  ], { cwd: ROOT, stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: TARGET } });
}

if (await portOpen()) throw new Error('Port 4445 is in use. Close the other test copy of the app first.');
rmSync(DATA, { recursive: true, force: true });
mkdirSync(IMAGES, { recursive: true });
const app = spawn(join(TARGET, 'debug/tauri-app'), { stdio: 'ignore' });

try {
  for (let i = 0; !(await portOpen()); i++) {
    if (i > 60) throw new Error('The app did not start.');
    await sleep(500);
  }
  await sleep(2000);
  const session = `/session/${(await call('POST', '/session', { capabilities: { alwaysMatch: {} } })).sessionId}`;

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

  /** Saves a picture. `ring` outlines what to click. `crop` limits it to one element. */
  async function shot(name, { ring, crop } = {}) {
    await run(`for (let i = 0; i < 50 && document.querySelector('[data-testid=toast]'); i++) await new Promise((r) => setTimeout(r, 100));`);
    const box = await run(`document.activeElement?.blur();
      const area = args[1] && await need(args[1]);
      if (area) area.scrollIntoView({ block: 'center' });
      if (args[0]) {
        const target = await need(args[0]);
        if (!area) target.scrollIntoView({ block: 'nearest' });
        const r = target.getBoundingClientRect(), d = document.createElement('div');
        d.dataset.ring = '';
        d.style.cssText = 'position:fixed;z-index:99999;pointer-events:none;border:4px solid #f59e0b;border-radius:10px;left:'
          + (r.left - 7) + 'px;top:' + (r.top - 7) + 'px;width:' + (r.width + 14) + 'px;height:' + (r.height + 14) + 'px;box-sizing:border-box';
        document.body.append(d);
      }
      const b = area?.getBoundingClientRect(), pad = 16;
      const x = b ? Math.max(0, b.left - pad) : 0, y = b ? Math.max(0, b.top - pad) : 0;
      return { x, y, w: (b ? Math.min(innerWidth, b.right + pad) : innerWidth) - x,
        h: (b ? Math.min(innerHeight, b.bottom + pad) : Math.min(innerHeight, document.querySelector('[data-testid=sidebar]').getBoundingClientRect().bottom)) - y, scale: devicePixelRatio };`, ring ?? null, crop ?? null);
    await sleep(400);
    const file = join(IMAGES, `${name}.png`);
    writeFileSync(file, Buffer.from(await call('GET', `${session}/screenshot`), 'base64'));
    const px = (n) => String(Math.round(n * box.scale));
    execFileSync('sips', ['-c', px(box.h), px(box.w), '--cropOffset', px(box.y), px(box.x), file], { stdio: 'ignore' });
    if (box.w * box.scale > 1600) execFileSync('sips', ['--resampleWidth', '1600', file], { stdio: 'ignore' });
    await run(`document.querySelectorAll('[data-ring]').forEach((e) => e.remove());`);
    console.log(`  ${name}.png`);
  }

  const DIALOG = '[data-testid=modal] > *';
  const csv = join(ROOT, 'docs/guide/examples/bank-example.csv');

  // Freeze today's date, use the light theme, and answer the file picker with the example file.
  await run(`window.docsFile = args[1]; const Real = Date, now = new Real(args[0]).getTime();
    window.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(now); } static now() { return now; } };
    const realFetch = window.fetch;
    window.fetch = (url, init) => decodeURIComponent(String(url)).includes('plugin:dialog|open')
      ? Promise.resolve(new Response(JSON.stringify(window.docsFile), { headers: { 'content-type': 'application/json', 'Tauri-Response': 'ok' } }))
      : realFetch(url, init);
    document.documentElement.setAttribute('data-theme', 'light');`, TODAY, csv);

  console.log('Getting started');
  await shot('setup-welcome', { ring: 'text=Get started' });
  await click('text=Get started');
  await fill('[data-testid=onboarding-account-name]', 'Everyday Checking');
  await fill('[data-testid=onboarding-balance]', '2000.00');
  await shot('setup-account', { ring: 'text=Create account' });
  await click('text=Create account');
  await shot('setup-categories', { ring: 'text=Start using PrivacyFinance' });
  await click('text=Start using PrivacyFinance');
  await click('[data-testid=nav-dashboard]');
  await shot('dashboard-empty');

  console.log('Accounts');
  await click('[data-testid=nav-accounts]');
  await shot('accounts-add-button', { ring: 'text=+ Add Account' });
  for (const [name, balance] of [['Blue Card', '-600.00'], ['Green Card', '-1500.00']]) {
    await click('text=+ Add Account');
    await fill('[data-testid=account-name-input]', name);
    await fill('[data-testid=account-type-select]', 'Credit Card');
    await fill('[data-testid=account-balance-input]', balance);
    if (name === 'Blue Card') await shot('accounts-card-form', { ring: '[data-testid=account-balance-input]', crop: DIALOG });
    await click('[data-testid=create-account-btn]');
  }
  await includes('[data-testid=main-content]', '-$1,500.00');
  await shot('accounts-list');

  console.log('Import');
  /** Goes through the import steps, up to and including the Import button. */
  async function importExample(picture = async () => {}) {
    await click('[data-testid=nav-import]');
    await click('text=Browse…');
    await fill('[data-testid=main-content] select', 'Everyday Checking');
    await includes('[data-testid=main-content]', 'bank-example.csv');
    await picture('import-1-file', { ring: 'text=Preview →' });
    await click('text=Preview →');
    await picture('import-2-preview', { ring: 'text=Map Columns →' });
    await click('text=Map Columns →');
    await fill('[data-testid=main-content] tbody tr:nth-child(2) select', 'Payee');
    await run(`[...document.querySelectorAll('[data-testid=main-content] select')].find((s) => s.value === '%Y-%m-%d').id = 'docs-date-format'`);
    await fill('#docs-date-format', 'MM/DD/YYYY');
    await picture('import-3-map', { ring: 'text=Import →' });
    await click('text=Import →');
  }
  const importCounts = async () => (await text('[data-testid=import-result-summary]')).replace(/\s+/g, ' ').trim();

  await importExample();
  assert.equal(await importCounts(), '6 Imported 0 Duplicates 0 Errors');
  await click('text=Undo Import');
  await includes('[data-testid=main-content]', '6 transactions removed.');
  await click('[data-testid=nav-accounts]');
  await includes('[data-testid=main-content]', '$2,000.00');

  await importExample(shot);
  assert.equal(await importCounts(), '6 Imported 0 Duplicates 0 Errors');
  await shot('import-4-results', { ring: 'text=View Transactions' });
  await click('text=View Transactions');
  await includes('[data-testid=main-content]', 'Pizza Palace');
  await shot('import-5-transactions');
  await click('[data-testid=nav-accounts]');
  await includes('[data-testid=main-content]', '$3,348.80');

  await importExample();
  assert.equal(await importCounts(), '0 Imported 6 Duplicates 0 Errors');

  console.log('Debt payoff');
  await click('[data-testid=nav-recurring]');
  await click('[data-testid=recurring-create-btn]');
  await fill('[data-testid=recurring-payee-input]', 'Car Loan Co');
  await fill('[data-testid=recurring-amount-input]', '220');
  await run(`const d = [...document.querySelectorAll('[data-testid=modal] input[type=date]')][0]; d.id = 'docs-start-date';`);
  await fill('#docs-start-date', '2027-02-08');
  await click('#isDebt');
  await shot('debt-recurring-checkbox', { ring: 'text=This pays a debt', crop: DIALOG });
  await click('[data-testid=recurring-submit-btn]');

  await click('[data-testid=nav-debts]');
  await includes('[data-testid=debt-suggestions]', 'Car Loan Co');
  await shot('debt-suggestions', { ring: '[aria-label="Add Blue Card"]' });

  await click('[aria-label="Add Blue Card"]');
  await fill('#debt-apr', '18');
  await fill('#debt-min', '50');
  await shot('debt-add-card', { ring: 'text=Save', crop: DIALOG });
  await click('[data-testid=debt-save]');
  await click('[aria-label="Add Green Card"]');
  await fill('#debt-apr', '26');
  await fill('#debt-min', '60');
  await click('[data-testid=debt-save]');
  await click('[aria-label="Add Car Loan Co"]');
  await fill('#debt-name', 'Car Loan');
  await fill('#debt-balance', '6000');
  await fill('#debt-apr', '6');
  await click('[data-testid=debt-save]');
  await click('[data-testid=debt-add]');
  await fill('#debt-name', 'Home Loan');
  await fill('#debt-kind', 'Mortgage');
  await fill('#debt-balance', '180000');
  await fill('#debt-apr', '6');
  await fill('#debt-min', '1150');
  await shot('debt-add-mortgage', { crop: DIALOG });
  await click('[data-testid=debt-save]');
  await fill('#debt-extra', '100');
  await includes('[data-testid=debt-monthly-total]', '$1,580.00');
  await shot('debt-plan');
  await shot('debt-order', { crop: 'section:last-of-type' });
  // Every number quoted in docs/guide/debt-snowball.md.
  for (const fact of [
    '$1,480.00 in payments + $100.00 extra', 'Goes up to $210.00 a month from Jun 2027',
    'Goes up to $430.00 a month from Jan 2028', 'Goes up to $1,580.00 a month from Oct 2028',
    'Highest rate first saves $45.56 in interest', 'Jan 2042', 'Mar 2052', '$96,861.64', '$168,914.33',
  ]) await includes('[data-testid=main-content]', fact);

  // Paying a card: a transfer shows up as "paid so far".
  await click('[data-testid=nav-transactions]');
  await click('text=⇅ Transfer');
  await run(`const [from, to] = document.querySelectorAll('[data-testid=modal] select'); from.id = 'docs-from'; to.id = 'docs-to';`);
  await fill('#docs-from', 'Everyday Checking');
  await fill('#docs-to', 'Blue Card');
  await fill('[data-testid=transfer-amount]', '150');
  await shot('debt-transfer', { ring: '[data-testid=transfer-submit-btn]', crop: DIALOG });
  await click('[data-testid=transfer-submit-btn]');
  await click('[data-testid=nav-debts]');
  await includes('[data-testid="debt-row-Blue Card"]', '$150.00 paid so far');
  await shot('debt-paid', { ring: '[data-testid="debt-row-Blue Card"] td:nth-child(4)', crop: 'section:has([data-testid^=debt-row])' });

  // A card file that lists purchases as plus numbers.
  await run('window.docsFile = args[0]', join(ROOT, 'docs/guide/examples/card-example.csv'));
  await click('[data-testid=nav-import]');
  await click('text=Browse…');
  await fill('[data-testid=main-content] select', 'Green Card');
  await click('text=Preview →');
  await click('text=Map Columns →');
  await fill('[data-testid=main-content] tbody tr:nth-child(2) select', 'Payee');
  await run(`const all = [...document.querySelectorAll('[data-testid=main-content] select')];
    all.find((s) => s.value === '%Y-%m-%d').id = 'docs-date-format'; all.find((s) => s.value === 'single').id = 'docs-amount-format';`);
  await fill('#docs-date-format', 'MM/DD/YYYY');
  await fill('#docs-amount-format', 'Single column (positive = expense)');
  await shot('import-card-flip', { ring: '#docs-amount-format' });
  await click('text=Import →');
  assert.equal(await importCounts(), '3 Imported 0 Duplicates 0 Errors');
  // $1,500.00 owed + $18.40 + $45.00 - $60.00 paid
  await click('[data-testid=nav-accounts]');
  await includes('[data-testid=main-content]', '-$1,503.40');
} finally {
  app.kill();
}

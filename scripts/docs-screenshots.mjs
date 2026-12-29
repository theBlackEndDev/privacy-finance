// Takes every screenshot in docs/guide by following the guide's steps in the real app.
//
//   npm run docs:screenshots            build the docs copy of the app, then take screenshots
//   npm run docs:screenshots -- --skip-build
//
// The docs copy has its own app identifier, so it has its own database. Your real
// data is never opened. macOS only (it crops pictures with sips).
import { spawn, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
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
const app = spawn(join(TARGET, 'debug/privacy-finance'), { stdio: 'ignore' });
// Backups and exports made while taking pictures go here, and nowhere else.
const SAVED = mkdtempSync(join(tmpdir(), 'pf-docs-'));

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
        h: (b ? Math.min(innerHeight, b.bottom + pad) : Math.min(innerHeight, document.querySelector('[data-testid=sidebar]')?.getBoundingClientRect().bottom ?? innerHeight)) - y, scale: devicePixelRatio };`, ring ?? null, crop ?? null);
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

  // Freeze today's date, use the light theme, and answer the file pickers. The open
  // picker gives back `window.docsFile`, the save picker `window.docsSave`.
  const prepare = () => run(`window.docsFile = args[1]; const Real = Date, now = new Real(args[0]).getTime();
    window.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(now); } static now() { return now; } };
    const realFetch = window.fetch;
    const picked = (path) => Promise.resolve(new Response(JSON.stringify(path), { headers: { 'content-type': 'application/json', 'Tauri-Response': 'ok' } }));
    window.fetch = (url, init) => {
      const to = decodeURIComponent(String(url));
      if (to.includes('plugin:dialog|open')) return picked(window.docsFile);
      if (to.includes('plugin:dialog|save')) return picked(window.docsSave);
      return realFetch(url, init);
    };
    document.documentElement.setAttribute('data-theme', 'light');`, TODAY, csv);
  await prepare();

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
  await click('text=Remove Transactions');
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
  await fill('[data-testid=transfer-from-account]', 'Everyday Checking');
  await fill('[data-testid=transfer-to-account]', 'Blue Card');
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

  /** Opens the transaction whose row shows every one of these words. */
  async function openRow(...words) {
    await run(`for (let i = 0; i < 50; i++) {
        const row = [...document.querySelectorAll('[data-testid^=tx-row-]')].find((r) => args.every((w) => r.textContent.includes(w)));
        if (row) return row.click();
        await new Promise((r) => setTimeout(r, 100));
      }
      throw new Error('No row ' + args.join(' '));`, ...words);
    await sleep(500);
  }
  const scrollTo = (s) => run(`(await need(args[0])).scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 200));`, s);

  // The test window is often hidden behind others, where animations stall, and the
  // real mouse may rest on it. Turn off both for the pictures from here on.
  const steady = () => run(`const s = document.createElement('style');
    s.textContent = '* { transition: none !important; animation: none !important; pointer-events: none !important; }';
    document.head.append(s);
    window.requestAnimationFrame = (f) => setTimeout(() => f(performance.now()), 16);
    window.cancelAnimationFrame = clearTimeout;`);
  await steady();
  const section = (n) => `[data-testid=settings-modal] > div:nth-child(${n})`;

  console.log('Categories');
  // The card file listed our card payment as money in. Fix it the way import.md says.
  await click('[data-testid=nav-transactions]');
  await openRow('Payment Thank You');
  await click('[data-testid=tx-edit-delete]');
  await click('[data-testid=confirm-yes]');
  await click('text=⇅ Transfer');
  await fill('[data-testid=transfer-from-account]', 'Everyday Checking');
  await fill('[data-testid=transfer-to-account]', 'Green Card');
  await fill('[data-testid=transfer-amount]', '60');
  await fill('[data-testid=modal] input[type=date]', '2027-01-10');
  await click('[data-testid=transfer-submit-btn]');

  await click('[data-testid=nav-transactions]');
  for (const [payee, category] of [
    ['Power Company', 'Utilities'], ['Paycheck', 'Salary'], ['Car Loan Co', 'Transportation'],
    ['Pizza Palace', 'Food'], ['Book Nook', 'Education'], ['Shoe Barn', 'Shopping'],
  ]) {
    await openRow(payee);
    await fill('#tx-edit-category', category);
    if (payee === 'Power Company') await shot('categories-pick', { ring: '#tx-edit-category', crop: DIALOG });
    await click('[data-testid=tx-edit-save]');
  }

  await click('[data-testid=nav-rules]');
  await click('[data-testid=rule-create-btn]');
  await fill('[data-testid=rule-name-input]', 'Sunny Market is food');
  await fill('[data-testid=rule-pattern-input]', 'Sunny');
  await fill('[data-testid=rule-category-select]', 'Food');
  await shot('categories-rule-form', { ring: '[data-testid=rule-submit-btn]', crop: DIALOG });
  await click('[data-testid=rule-submit-btn]');
  await click('[data-testid=rule-test-btn]');
  await includes('[data-testid=modal]', 'Found 2 matching transactions');
  await click('[data-testid=modal-close]');
  await click('[data-testid=rule-apply-all-btn]');
  await includes('body', 'Categorized 2 transactions');
  await includes('[data-testid^=rule-row] td:nth-child(5)', '2');
  await shot('categories-rules', { ring: '[data-testid=rule-apply-all-btn]' });

  // Tags and a split, both on the same purchase.
  await click('[data-testid=nav-transactions]');
  await openRow('Sunny Market', '61.35');
  await click('text=+ Add tag');
  await fill('[data-testid=tag-input]', 'Party');
  await click('[data-testid=tag-create-btn]');
  await click('text=+ Add tag'); // closes the list
  await includes('[data-testid=tag-picker]', 'Party');
  await click('text=Split Transaction');
  await fill('[aria-label="Category for split 1"]', 'Food');
  await fill('[aria-label="Amount for split 1"]', '41.35');
  await click('text=+ Add row');
  await fill('[aria-label="Category for split 2"]', 'Shopping');
  await fill('[aria-label="Amount for split 2"]', '20.00');
  await includes('[data-testid=tx-edit-modal]', '$61.35 / $61.35');
  // A little smaller, so the whole dialog fits in the picture.
  await run(`const d = document.querySelector('[data-modal-content]'); d.style.maxHeight = 'none'; d.style.transform = 'scale(0.9)';`);
  await shot('categories-split', { ring: 'text=Save Splits', crop: DIALOG });
  await click('text=Save Splits');
  await click('[data-testid=modal-close]');
  await includes('[data-testid=main-content]', 'Split');
  await includes('[data-testid=main-content]', 'Party');
  // A split purchase keeps its total until the splits are removed.
  await openRow('Sunny Market', '61.35');
  await fill('[data-testid=tx-edit-amount]', '70');
  await click('[data-testid=tx-edit-save]');
  await includes('[data-testid=tx-edit-modal]', 'delete its splits first');
  await includes('[data-testid=tx-edit-modal]', 'Remove Splits');
  await click('[data-testid=modal-close]');

  console.log('Budgets');
  async function addRecurring({ type, payee, amount, category, frequency, start }, picture) {
    await click('[data-testid=recurring-create-btn]');
    await fill('#recurring-account', 'Everyday Checking');
    await fill('#recurring-type', type);
    await fill('[data-testid=recurring-payee-input]', payee);
    await fill('[data-testid=recurring-amount-input]', amount);
    await fill('#recurring-category', category);
    await fill('[data-testid=recurring-freq-select]', frequency);
    await fill('#recurring-start-date', start);
    if (picture) await picture();
    await click('[data-testid=recurring-submit-btn]');
  }
  await click('[data-testid=nav-recurring]');
  await addRecurring(
    { type: 'Expense', payee: 'Water Company', amount: '35', category: 'Utilities', frequency: 'Monthly', start: '2027-02-03' },
    () => shot('budgets-recurring-form', { ring: 'label[for=autoPost]', crop: DIALOG }),
  );
  await addRecurring({ type: 'Income', payee: 'Paycheck', amount: '1800', category: 'Salary', frequency: 'Bi-weekly', start: '2027-01-18' });
  for (const fact of ['Water Company', '2027-02-03', '2027-01-18']) await includes('[data-testid=main-content]', fact);

  await click('[data-testid=nav-budgets]');
  await includes('[data-testid=budget-month-nav]', 'January 2027');
  const budgeted = (name) => `[aria-label="Budgeted amount for ${name}"]`;
  for (const [name, amount] of [['Food', '400'], ['Utilities', '90'], ['Transportation', '220'], ['Shopping', '100'], ['Education', '30']]) {
    await fill(budgeted(name), amount);
    await sleep(500);
  }
  await click('[aria-label="Rollover for Food"]');
  // Every number quoted in docs/guide/budgets.md for January.
  const row = (name) => `[role=row]:has([aria-label="${name} details"])`;
  await includes(row('Food'), '$119.05');
  await includes(row('Food'), '$280.95');
  await includes(row('Utilities'), '$92.15');
  await includes(row('Utilities'), '-$2.15');
  await includes('[aria-label="Budget grid"]', '$840.00');
  await includes('[aria-label="Budget grid"]', '$514.60');
  await includes('[aria-label="Budget grid"]', '$325.40');
  await includes('[data-testid=main-content]', '$960.00');
  await click('text=▼Lifestyle'); // folded up, so the Totals line fits
  await shot('budgets-amounts', { ring: budgeted('Food') });

  await click('[aria-label="Food details"]');
  await fill('[aria-label="Monthly target for Food"]', '350');
  await includes('[role=dialog]', 'ACTIVITY (3)');
  await shot('budgets-target', { ring: '[aria-label="Monthly target for Food"]', crop: '[role=dialog]' });
  await click('[aria-label="Close panel"]');

  await click('[data-testid=budget-next-month]');
  await includes('[data-testid=budget-month-nav]', 'February 2027');
  await click('[data-testid=budget-copy-btn]');
  await click('text=Apply Rollover');
  await includes(row('Food'), '$680.95');
  await includes('[data-testid=main-content]', '-$840.00');
  await shot('budgets-rollover', { ring: 'text=Apply Rollover' });

  console.log('Monthly check-in');
  await click('[data-testid=nav-reconciliation]');
  await run(`const list = await need('[data-testid=recon-account-select]');
    [...list.querySelectorAll('button')].find((b) => b.textContent.includes('Everyday Checking')).click();`);
  await sleep(500);
  await includes('[data-testid=main-content]', 'Reconcile: Everyday Checking');
  await fill('[data-testid=recon-date-input]', '2027-01-15');
  await fill('[data-testid=recon-balance-input]', '3138.80');
  await shot('checkin-reconcile-start', { ring: '[data-testid=recon-start-btn]' });
  await click('[data-testid=recon-start-btn]');
  for (const fact of ['$210.00', '$3,348.80', '$3,138.80', '$150.00', '$60.00']) {
    await includes('[data-testid=main-content]', fact);
  }
  assert.equal(await run(`return document.querySelectorAll('[data-testid=main-content] input[type=checkbox]').length`), 2);
  for (let i = 0; i < 2; i++) {
    await run(`document.querySelectorAll('[data-testid=main-content] input[type=checkbox]')[args[0]].click()`, i);
    await sleep(500);
  }
  await includes('[data-testid=main-content]', '$0.00');
  await shot('checkin-reconcile-done', { ring: 'text=Complete Reconciliation' });
  await click('text=Complete Reconciliation');
  await includes('[data-testid=main-content]', '2 transactions cleared for Everyday Checking.');
  await click('text=Done');

  await click('[data-testid=nav-dashboard]');
  for (const fact of ['$1,800.00', '$514.60', '$1,285.40']) await includes('[data-testid=dashboard-summary]', fact);
  await sleep(2500); // the charts draw themselves
  assert.ok(await run(`return document.querySelectorAll('[data-testid=main-content] .recharts-sector').length`) > 0);
  // Leave out the lower half of the page, which would be cut in two.
  await run(`document.querySelector('[data-testid=dashboard-summary]').lastElementChild.style.display = 'none'`);
  await shot('checkin-dashboard', { crop: '[data-testid=dashboard-summary]' });
  await click('[data-testid=nav-reports]');
  await click('[data-testid=report-tab-categories]');
  await includes('[data-testid=main-content]', '$119.05'); // Food counts only its share of the split
  await click('[data-testid=report-tab-tags]');
  await includes('[data-testid=main-content]', 'Party');
  await includes('[data-testid=main-content]', '$61.35');

  console.log('Search');
  await click('[data-testid=nav-accounts]');
  const ask = async (question, ...facts) => {
    await fill('[data-testid=search-input]', '');
    await sleep(500);
    await fill('[data-testid=search-input]', question);
    for (const fact of facts) await includes('[data-testid=search-results]', fact);
  };
  await ask('pizza', 'Pizza Palace', '$23.50');
  await shot('search-word', { ring: '[data-testid=search-results] [role=option]' });
  await ask('how much did I spend on food?', 'Understood as: Spending in Food', '$119.05');
  await shot('search-question', { ring: '[data-testid=ai-search-interpretation]' });
  await ask('where does my money go?', 'Car Loan Co', '$220.00');
  await shot('search-payees');
  await fill('[data-testid=search-input]', '');
  await sleep(500);

  await click('[data-testid=nav-settings]');
  await includes('[data-testid=settings-modal]', '~1 GB download');
  await includes('[data-testid=settings-modal]', 'Not installed');
  await shot('search-model', { ring: 'text=Install AI Search', crop: section(8) });

  console.log('Backup');
  const backup = join(SAVED, 'privacyfinance-backup-2027-01-15.db');
  await run('window.docsSave = args[0]; window.docsFile = args[0]', backup);
  await shot('backup-create', { ring: 'text=Create Backup', crop: section(4) });
  await click('text=Create Backup');
  await includes('body', 'Backup created successfully');
  assert.ok(statSync(backup).size > 0);
  await click('text=Restore from Backup');
  for (const fact of ['Restore this backup?', 'Accounts: 3', 'Transactions: 12', 'Your current data will be replaced']) {
    await includes('[data-testid=settings-modal]', fact);
  }
  await shot('backup-restore', { ring: 'text=Confirm Restore', crop: section(4) });
  await click('[data-testid=modal-close]');

  const openSettings = () => click('[data-testid=nav-settings]');
  const reload = async () => {
    await run('setTimeout(() => location.reload(), 100)');
    await sleep(3000);
    await prepare();
  };

  // Restoring really does bring back what the backup had.
  await click('[data-testid=nav-transactions]');
  await openRow('Pizza Palace');
  await click('[data-testid=tx-edit-delete]');
  await click('[data-testid=confirm-yes]');
  await openSettings();
  await run('window.docsFile = args[0]', backup);
  await click('text=Restore from Backup');
  await click('text=Confirm Restore');
  await sleep(2500);
  await prepare();
  await steady();
  await click('[data-testid=nav-transactions]');
  await includes('[data-testid=main-content]', 'Pizza Palace');

  await click('[data-testid=export-btn]');
  const csvOut = join(SAVED, 'privacyfinance-export-2027-01-15.csv');
  await run('window.docsSave = args[0]', csvOut);
  await fill('[data-testid=modal] [aria-label="From date"]', '2027-01-01');
  await fill('[data-testid=modal] [aria-label="To date"]', '2027-01-31');
  await shot('backup-export', { ring: '[data-testid=export-download-btn]', crop: DIALOG });

  // Lock the app with a password. Only this throwaway copy of the app is locked.
  const password = 'docs-only-example';
  await click('[data-testid=modal-close]');
  await openSettings();
  await fill('#enc-password', password);
  await fill('#enc-confirm', password);
  await shot('backup-password', { ring: 'text=Enable Encryption', crop: section(5) });
  await click('text=Enable Encryption');
  await includes('[data-testid=settings-modal]', 'Encrypted');
  const locked = join(SAVED, 'locked.db');
  await run('window.docsSave = args[0]', locked);
  await click('text=Create Backup');
  await includes('body', 'Backup created successfully');
  assert.notEqual(readFileSync(locked).subarray(0, 15).toString(), 'SQLite format 3');

  await reload();
  await includes('body', 'If you forget your password, data recovery is impossible.');
  await fill('#unlock-password', 'not-the-password');
  await click('text=Unlock');
  await includes('body', 'Incorrect password');
  await fill('#unlock-password', password);
  await click('text=Unlock');
  await includes('[data-testid=sidebar]', 'Settings');

  // Export is not locked, even when the app is.
  await click('[data-testid=nav-transactions]');
  await click('[data-testid=export-btn]');
  await run('window.docsSave = args[0]', csvOut);
  await click('[data-testid=export-download-btn]');
  await includes('[data-testid=modal]', 'Exported 12 transactions');
  assert.match(readFileSync(csvOut, 'utf8'), /Pizza Palace/);
  await click('[data-testid=modal-close]');

  // Turn the password off: the locked backup still asks for it.
  await openSettings();
  await fill('[aria-label="Current password to disable encryption"]', password);
  await click('text=Disable');
  await includes('[data-testid=settings-modal]', 'Not encrypted');
  await run('window.docsFile = args[0]', locked);
  await click('text=Restore from Backup');
  await includes('[data-testid=settings-modal]', 'This backup is encrypted. Enter the password it was made with.');
  await fill('#backup-password', password);
  await click('text=Continue');
  await includes('[data-testid=settings-modal]', 'Restore this backup?');
  await includes('[data-testid=settings-modal]', 'Your encryption setting and password stay the same.');
  await click('[data-testid=modal-close]');

  // Delete All Data, last of all.
  await openSettings();
  await click('text=Delete All Data');
  await click('text=Yes, I want to delete everything');
  await click('text=DELETE EVERYTHING');
  await sleep(2500);
  await includes('body', 'Get started');
  assert.ok(statSync(backup).size > 0, 'the backup file is still there');
} finally {
  app.kill();
  rmSync(SAVED, { recursive: true, force: true });
}

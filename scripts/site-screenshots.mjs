// Takes the website's pictures: the real app, filled with a made-up household.
//
//   npm run site:screenshots -- <output folder> [--skip-build]
//
// Uses the docs copy of the app (see lib/app-driver.mjs), so your real data is never
// opened. Every name and number here is invented. Needs a 2x screen and `magick`.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';
import assert from 'node:assert/strict';
import { buildApp, sleep, startApp } from './lib/app-driver.mjs';

const TODAY = '2026-12-29';
const WIDTH = 1200;
const HEIGHT = 800;

const folder = process.argv.slice(2).find((a) => !a.startsWith('--'));
if (!folder) throw new Error('Say where to put the pictures: npm run site:screenshots -- <folder>');
const OUT = resolve(folder);

// ---- The household ----------------------------------------------------------
// Money is written in dollars and sent to the app in cents.
const cents = (dollars) => Math.round(dollars * 100);
const date = (month, day) => `2026-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;

// `end` is the balance today. Opening balances are worked out from it.
const ACCOUNTS = [
  { key: 'checking', name: 'Everyday Checking', type: 'checking', end: 3846.52 },
  { key: 'savings', name: 'High-Yield Savings', type: 'savings', end: 12480.17 },
  { key: 'travel', name: 'Travel Card', type: 'credit_card', end: -2140.35 },
  { key: 'cashback', name: 'Cash Back Card', type: 'credit_card', end: -864.20 },
];

const transactions = [];
const transfers = [];
const add = (month, day, payee, amount, category, { account = 'checking', kind = 'expense', tag } = {}) =>
  transactions.push({ account, date: date(month, day), payee, amount, category, kind, tag });
const pay = (month, day, amount) => add(month, day, 'Bluebird Studio Payroll', amount, 'Salary', { kind: 'income' });

// The same bills every month.
const ELECTRIC = [128.40, 141.15, 112.80, 88.35, 96.70, 118.25];
const WATER = [46.20, 49.75, 44.10, 39.85, 41.30, 43.10];
const INTEREST = [17.42, 21.18, 25.06, 28.91, 33.10, 37.84];
[7, 8, 9, 10, 11, 12].forEach((month, i) => {
  pay(month, 1, 2600);
  pay(month, 15, 2600);
  add(month, 28, 'Savings Interest', INTEREST[i], 'Investments', { account: 'savings', kind: 'income' });
  add(month, 2, 'Oakline Home Loans', 1685, 'Housing');
  add(month, 5, 'Ridgeway Auto Finance', 315, 'Transportation');
  add(month, 8, 'Fiberline Internet', 65, 'Utilities');
  add(month, 9, 'Volt Valley Electric', ELECTRIC[i], null);
  add(month, 12, 'Clearwater Utilities', WATER[i], 'Utilities');
  add(month, 18, 'Tidewave Mobile', 48, 'Utilities');
  add(month, 11, 'Streamhouse TV', 15.99, null, { account: 'cashback' });
  add(month, 19, 'Tunebox Music', 10.99, 'Subscriptions', { account: 'cashback' });
  add(month, 25, 'CloudNest Storage', 2.99, 'Subscriptions', { account: 'cashback' });
  transfers.push({ from: 'checking', to: 'travel', date: date(month, 10), amount: 70, note: 'Card payment' });
  transfers.push({ from: 'checking', to: 'savings', date: date(month, 16), amount: 1200, note: 'Monthly savings' });
  transfers.push({ from: 'checking', to: 'cashback', date: date(month, 21), amount: 235, note: 'Card payment' });
});

// Everyday spending, July to November. Some months cost more than others.
const FACTOR = [1.04, 1.12, 0.93, 0.98, 1.10];
const USUAL = [
  [3, 'Maple Street Market', 112.40], [10, 'Maple Street Market', 96.85], [17, 'Maple Street Market', 124.15],
  [24, 'Maple Street Market', 103.90], [4, 'Copper Kettle Coffee', 6.85], [13, 'Copper Kettle Coffee', 9.40],
  [26, 'Copper Kettle Coffee', 7.75], [6, 'Pinewood Fuel', 43.20], [21, 'Pinewood Fuel', 39.75],
  [14, 'Harbor Noodle Bar', 46.80, 'Food'], [23, 'Ember & Oak Grill', 72.35, 'Food'],
  [15, 'Thread & Needle Apparel', 74.50, 'Shopping'], [19, 'Cornerstone Home Goods', 108.60, 'Shopping'],
  [27, 'Little Acorn Books', 32.25, 'Shopping'], [11, 'Brightside Pharmacy', 23.65, 'Healthcare'],
  [16, 'Lantern Cinema', 32, 'Entertainment'], [22, 'Ironleaf Climbing', 54, 'Entertainment'],
];
[7, 8, 9, 10, 11].forEach((month, i) => {
  for (const [day, payee, amount, category = null] of USUAL) {
    add(month, day, payee, Math.round(amount * FACTOR[i] * 100) / 100, category,
      day === 13 ? { tag: 'Work' } : {});
  }
});
const away = { account: 'travel', tag: 'Vacation' };
add(8, 7, 'Seabreeze Inn', 486, 'Entertainment', away);
add(8, 7, 'Harbor Ferry Lines', 84, 'Transportation', away);
add(8, 8, 'Driftwood Seafood', 112.75, 'Food', away);
add(10, 14, 'Alder Family Clinic', 85, 'Healthcare');

// December, the month on show.
const SPLIT = { payee: 'Cornerstone Home Goods', date: date(12, 22), parts: [['Shopping', 96.80], ['Food', 51.50]] };
for (const [day, payee, amount, category, tag] of [
  [3, 'Maple Street Market', 118.42], [4, 'Copper Kettle Coffee', 6.85, null, 'Work'],
  [6, 'Cornerstone Home Goods', 42.15, 'Shopping'], [6, 'Pinewood Fuel', 42.18],
  [10, 'Maple Street Market', 96.30], [11, 'Brightside Pharmacy', 24.60, 'Healthcare'],
  [11, 'Copper Kettle Coffee', 9.40], [12, 'Thread & Needle Apparel', 86.40, 'Shopping', 'Gifts'],
  [13, 'Harbor Noodle Bar', 42.60, 'Food'], [16, 'Lantern Cinema', 32, 'Entertainment'],
  [17, 'Maple Street Market', 132.75], [18, 'Little Acorn Books', 54.25, 'Shopping', 'Gifts'],
  [19, 'Riverside Lanes', 46.50, 'Entertainment'], [20, 'Ember & Oak Grill', 68.40, 'Food'],
  [22, SPLIT.payee, 148.30, 'Shopping'], [23, 'Kite & Key Toys', 112.60, 'Shopping', 'Gifts'],
  [24, 'Maple Street Market', 141.18], [27, 'Pinewood Fuel', 39.75], [28, 'Copper Kettle Coffee', 7.75, null, 'Work'],
]) add(12, day, payee, amount, category ?? null, { tag });

// A category of `null` above is filled in by one of these.
const RULES = [
  ['Groceries', 'Maple Street', 'Food'],
  ['Coffee stops', 'Copper Kettle', 'Food'],
  ['Gas fill-ups', 'Pinewood Fuel', 'Transportation'],
  ['Power bill', 'Volt Valley', 'Utilities'],
  ['TV streaming', 'Streamhouse', 'Subscriptions'],
];

const BUDGET = {
  Housing: 1685, Food: 700, Transportation: 450, Utilities: 300, Healthcare: 75,
  Entertainment: 150, Shopping: 350, Subscriptions: 40, 'Emergency Fund': 1000, Vacation: 400,
};
const SAVINGS_GOALS = [['Emergency Fund', '#10b981'], ['Vacation', '#0ea5e9']];
const UNUSED_CATEGORIES = ['Education', 'Personal', 'Other'];

const RECURRING = [
  ['Bluebird Studio Payroll', 2600, 'income', 'Salary', '2027-01-01'],
  ['Oakline Home Loans', 1685, 'expense', 'Housing', '2027-01-02', true],
  ['Ridgeway Auto Finance', 315, 'expense', 'Transportation', '2027-01-05', true],
  ['Fiberline Internet', 65, 'expense', 'Utilities', '2027-01-08'],
  ['Streamhouse TV', 15.99, 'expense', 'Subscriptions', '2027-01-11'],
  ['Bluebird Studio Payroll', 2600, 'income', 'Salary', '2027-01-15'],
];

// [name, kind, balance, APR %, minimum payment, account, payee]
const DEBTS = [
  ['Cash Back Card', 'credit_card', 0, 21.99, 35, 'cashback', null],
  ['Travel Card', 'credit_card', 0, 26.99, 70, 'travel', null],
  ['Car Loan', 'car_loan', 8420, 5.9, 315, null, 'Ridgeway Auto Finance'],
  ['Home Mortgage', 'mortgage', 214650, 6.125, 1380, null, 'Oakline Home Loans'],
];

// ---- Run --------------------------------------------------------------------
buildApp();
const { run, click, fill, text, includes, steady, setPageSize, screenshot, kill } = await startApp();
mkdirSync(OUT, { recursive: true });
const WORK = mkdtempSync(join(tmpdir(), 'pf-site-'));

try {
  const invoke = (command, args = {}) => run('return window.__TAURI_INTERNALS__.invoke(args[0], args[1])', command, args);

  // Accounts, then categories.
  const signed = (t) => (t.kind === 'income' ? cents(t.amount) : -cents(t.amount));
  const accountId = {};
  for (const [sortOrder, { key, name, type, end }] of ACCOUNTS.entries()) {
    const moved = transactions.filter((t) => t.account === key).reduce((sum, t) => sum + signed(t), 0)
      + transfers.reduce((sum, t) => sum + (t.to === key ? cents(t.amount) : t.from === key ? -cents(t.amount) : 0), 0);
    accountId[key] = (await invoke('create_account', {
      input: { name, type, openingBalance: cents(end) - moved, sortOrder },
    })).id;
  }

  const groups = await invoke('get_category_groups');
  const savingsGroup = groups.find((g) => g.name === 'Savings & Goals').id;
  for (const [i, [name, color]] of SAVINGS_GOALS.entries()) {
    await invoke('create_category', { input: { name, color, type: 'expense', groupId: savingsGroup, sortOrder: 20 + i } });
  }
  const categoryId = {};
  for (const c of await invoke('get_categories')) {
    if (UNUSED_CATEGORIES.includes(c.name)) await invoke('delete_category', { id: c.id });
    else categoryId[c.name] = c.id;
  }

  // Transactions, oldest first. The last few days are not yet cleared by the bank.
  const cleared = (d) => d <= date(12, 26);
  const tagId = {};
  for (const t of await invoke('get_all_tags')) tagId[t.name] = t.id;
  for (const [name, color] of [['Gifts', '#f43f5e'], ['Vacation', '#0ea5e9'], ['Work', '#8b5cf6']]) {
    tagId[name] = (await invoke('create_tag', { input: { name, color } })).id;
  }
  const all = [...transactions, ...transfers].sort((a, b) => a.date.localeCompare(b.date));
  for (const t of all) {
    if (t.from) {
      const legs = await invoke('create_transfer', {
        input: {
          fromAccountId: accountId[t.from], toAccountId: accountId[t.to], amount: cents(t.amount), date: t.date,
          description: t.note,
        },
      });
      if (cleared(t.date)) for (const leg of legs) await invoke('update_transaction', { id: leg.id, input: { isCleared: true } });
      continue;
    }
    assert.ok(t.date <= TODAY, `${t.payee} is in the future`);
    assert.ok(t.category === null || categoryId[t.category], `No category ${t.category}`);
    const { id } = await invoke('create_transaction', {
      input: {
        accountId: accountId[t.account], date: t.date, amount: cents(t.amount), kind: t.kind, payee: t.payee,
        categoryId: t.category && categoryId[t.category], isCleared: cleared(t.date),
      },
    });
    if (t.tag) await invoke('tag_transaction', { transactionId: id, tagId: tagId[t.tag] });
    if (t.payee === SPLIT.payee && t.date === SPLIT.date) {
      await invoke('create_splits', {
        transactionId: id,
        splits: SPLIT.parts.map(([name, amount]) => ({ categoryId: categoryId[name], amount: cents(amount), description: '' })),
      });
    }
  }

  // Rules fill in the blanks, which also counts how often each one was used.
  for (const [name, pattern, category] of RULES) {
    await invoke('create_rule', { input: { name, matchField: 'payee', matchType: 'contains', pattern, categoryId: categoryId[category] } });
  }
  assert.equal(await invoke('apply_rules_to_uncategorized'), transactions.filter((t) => t.category === null).length);

  await invoke('create_budget', { year: 2026, month: 12 });
  for (const item of (await invoke('get_budget', { year: 2026, month: 12 })).items) {
    assert.ok(item.categoryName in BUDGET, `No budget for ${item.categoryName}`);
    await invoke('update_budget_item', { itemId: item.itemId, input: { budgeted: cents(BUDGET[item.categoryName]) } });
  }

  for (const [payee, amount, kind, category, startDate, isDebt = false] of RECURRING) {
    await invoke('create_recurring', {
      input: {
        accountId: accountId.checking, payee, amount: cents(amount), kind, categoryId: categoryId[category],
        frequency: 'monthly', startDate, isDebt,
      },
    });
  }

  for (const [name, kind, balance, apr, min, account, payee] of DEBTS) {
    await invoke('save_debt', {
      id: null,
      input: {
        name, kind, accountId: account && accountId[account], payee, balance: cents(balance),
        balanceDate: '2026-12-20', aprMilli: Math.round(apr * 1000), minPayment: cents(min), basePayment: cents(min),
        monthlyCharges: 0, promoAprMilli: null, promoEndDate: null,
      },
    });
  }
  await invoke('set_setting', { key: 'debt_extra', value: String(cents(200)) });
  await invoke('set_setting', { key: 'onboarding_complete', value: 'true' });

  const size = await setPageSize(WIDTH, HEIGHT);
  assert.deepEqual(size, [WIDTH, HEIGHT, 2], `Need a ${WIDTH}x${HEIGHT} page on a 2x screen, got ${size}`);

  /** Loads the app again in this theme, with today's date fixed. */
  async function reload(theme) {
    await invoke('set_setting', { key: 'theme', value: theme });
    await run('setTimeout(() => location.reload(), 100)');
    await sleep(3000);
    await run(`const Real = Date, now = new Real(args[0]).getTime();
      window.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(now); } static now() { return now; } };
      // macOS pauses animation frames while the window is covered, which leaves charts half drawn.
      window.requestAnimationFrame = (f) => setTimeout(() => f(performance.now()), 16);
      window.cancelAnimationFrame = clearTimeout;`,
    `${TODAY}T10:00:00`);
    await steady();
    // The backend uses the real clock: once a recurring date has passed, a pop-up covers the pictures.
    assert.equal(await count('[data-testid=modal]'), 0, 'a pop-up is open. Move the dates in this script forward.');
  }

  const open = (view) => click(`[data-testid=nav-${view}]`);
  const count = (selector) => run('return document.querySelectorAll(args[0]).length', selector);

  async function shot(name) {
    await run(`for (let i = 0; i < 80 && document.querySelector('[data-testid=toast]'); i++) await new Promise((r) => setTimeout(r, 100));
      if (document.querySelector('[data-testid=toast]')) throw new Error('A message is still showing');
      document.activeElement?.blur();`);
    await sleep(2500); // charts draw themselves
    const png = join(WORK, `${name}.png`);
    const file = join(OUT, `${name}.webp`);
    writeFileSync(png, await screenshot());
    // The bottom of the window picture, as tall as the title bar, is blank.
    execFileSync('magick', [png, '-crop', `${WIDTH * 2}x${HEIGHT * 2}+0+0`, '+repage', '-quality', '85', file]);
    console.log(`  ${file}`);
  }

  await reload('light');

  await open('transactions');
  await includes('[data-testid=main-content]', 'Kite & Key Toys');
  await shot('privacyfinance-transactions-light');

  await open('budgets');
  await includes('[data-testid=budget-month-nav]', 'December 2026');
  await includes('[aria-label="Budget grid"]', '-$42.20');
  await shot('privacyfinance-budgets-light');

  await open('debts');
  await includes('[data-testid=debt-monthly-total]', '$2,000.00');
  await includes('[data-testid=debt-compare]', 'saves');
  // Past the totals, so the payments and the whole payoff order table fit together.
  await run(`document.querySelector('[data-testid=main-content]').scrollTop = 240`);
  await shot('privacyfinance-debts-light');

  await open('rules');
  await includes('[data-testid=main-content]', 'TV streaming');
  await shot('privacyfinance-rules-light');

  await open('recurring');
  await includes('[data-testid=main-content]', '2027-01-15');
  await shot('privacyfinance-recurring-light');

  await open('reports');
  await click('text=Last 6 Months');
  await includes('[data-testid=report-chart]', 'Total Income');
  await sleep(1000);
  assert.ok(await count('[data-testid=report-chart] .recharts-rectangle') >= 12, 'the report chart is not drawn');
  await shot('privacyfinance-reports-light');

  await reload('dark');

  await open('transactions');
  await open('dashboard');
  await includes('[data-testid=dashboard-month]', 'December 2026');
  for (let i = 0; i < 40 && !(await count('[data-testid=main-content] .recharts-sector')); i++) await sleep(500);
  assert.ok(await count('[data-testid=main-content] .recharts-sector') > 0, 'the dashboard ring is not drawn.');
  await shot('privacyfinance-dashboard-dark');

  // A password on the made-up data, so Settings shows encryption turned on.
  await invoke('enable_encryption', { password: randomUUID() });
  await click('[data-testid=nav-settings]');
  await includes('[data-testid=settings-modal]', 'Encrypted');
  assert.ok((await text('[data-testid=settings-modal]')).includes('Create Backup'));
  await shot('privacyfinance-settings-dark');
} finally {
  kill();
  rmSync(WORK, { recursive: true, force: true });
}

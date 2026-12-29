import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const SRC = join(process.cwd(), 'src');
const cssFiles = (readdirSync(SRC, { recursive: true }) as string[])
  .filter((f) => f.endsWith('.css'))
  .map((f) => ({ name: f, text: readFileSync(join(SRC, f), 'utf8') }));

const variables = readFileSync(join(SRC, 'styles/variables.css'), 'utf8');

function declarations(selector: string): Record<string, string> {
  const start = variables.indexOf(`${selector} {`);
  expect(start).toBeGreaterThanOrEqual(0);
  const block = variables.slice(start, variables.indexOf('}', start));
  return Object.fromEntries([...block.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}

const dark = declarations(':root, [data-theme="dark"]');
const themes = { dark, light: { ...dark, ...declarations('[data-theme="light"]') } };

function luminance(hex: string): number {
  expect(hex).toMatch(/^#[0-9a-f]{6}$/i);
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function ratio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const TEXT = [
  '--text-primary', '--text-secondary', '--text-muted', '--color-primary', '--color-accent',
  '--color-income', '--color-expense', '--color-transfer', '--color-success', '--color-danger',
];
const BACKGROUNDS = ['--bg-primary', '--bg-sidebar', '--bg-card', '--bg-input', '--bg-hover'];
const FILLS = [
  '--color-accent-fill', '--color-accent-fill-hover', '--color-income-fill',
  '--color-expense-fill', '--color-transfer-fill',
];

describe.each(Object.entries(themes))('%s theme contrast', (_, theme) => {
  it.each(TEXT)('%s text passes 4.5:1 on every background', (name) => {
    for (const bg of BACKGROUNDS) {
      expect(ratio(theme[name], theme[bg]), `${name} on ${bg}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it.each(FILLS)('white text passes 4.5:1 on %s', (name) => {
    expect(ratio('#ffffff', theme[name])).toBeGreaterThanOrEqual(4.5);
  });
});

describe('CSS variables', () => {
  it('never puts white text on a text colour', () => {
    for (const { name, text } of cssFiles) {
      for (const [rule] of text.matchAll(/\{[^}]*\}/g)) {
        if (!/(?<![-\w])color:\s*(#fff(fff)?|white)\b/.test(rule)) continue;
        expect(rule, name).not.toMatch(/background[^;]*var\(--color-(?![\w-]*fill)/);
      }
    }
  });

  it('every var(--x) used in src/**/*.css is defined', () => {
    const defined = new Set(cssFiles.flatMap(({ text }) => [...text.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1])));
    const missing = cssFiles.flatMap(({ name, text }) =>
      [...text.matchAll(/var\(\s*(--[\w-]+)/g)].filter((m) => !defined.has(m[1])).map((m) => `${name}: ${m[1]}`));
    expect(missing).toEqual([]);
  });
});

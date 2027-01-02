import { parseCurrency } from './formatCurrency';

/** True when the text adds or subtracts, like "+50" or "400 - 20". */
export function isAmountMath(text: string): boolean {
  return /[+\-\u2212]/.test(text);
}

/**
 * Work out an amount typed into a field that holds `current` cents.
 * "450" replaces it, "+50" and "-20" change it, and "400+50-20" is added up.
 * A sign with nothing after it yet is ignored. Returns null when it isn't clear.
 */
export function parseAmountEntry(text: string, current: number): number | null {
  const s = text.replace(/\u2212/g, '-').replace(/\s/g, '').replace(/[+-]$/, '');
  if (s === '') return text.trim() === '' ? 0 : current;

  const terms = s.match(/[+-]?[^+-]+/g) ?? [];
  if (terms.join('') !== s) return null;
  let total = /^[+-]/.test(s) ? current : 0;
  for (const term of terms) {
    const cents = parseCurrency(term.replace(/^[+-]/, ''));
    if (cents === null) return null;
    total += term.startsWith('-') ? -cents : cents;
  }
  return total;
}

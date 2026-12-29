let currencySymbol = '$';

/** Set the symbol used by formatCurrency and chart formatters. Default is "$". */
export function setCurrencySymbol(symbol: string): void {
  currencySymbol = symbol;
}

/** Get the currently configured currency symbol. */
export function getCurrencySymbol(): string {
  return currencySymbol;
}

/**
 * Format integer cents as a currency string.
 * e.g. 4299 → "$42.99", -4299 → "-$42.99"
 */
export function formatCurrency(cents: number): string {
  const negative = cents < 0;
  const abs = Math.abs(cents);
  const dollars = Math.floor(abs / 100);
  const centsRemainder = abs % 100;
  const formatted = `${currencySymbol}${dollars.toLocaleString('en-US')}.${String(centsRemainder).padStart(2, '0')}`;
  return negative ? `-${formatted}` : formatted;
}

/**
 * Parse a user-entered amount to cents, or null when it isn't clearly an amount.
 * The last "." or "," with 1 or 2 digits after it is the decimal point.
 * e.g. "42.99" → 4299, "$1,234.56" → 123456, "35,00" → 3500, "abc" → null
 */
export function parseCurrency(value: string): number | null {
  let s = value.trim().replace(/\u2212/g, '-').replace(currencySymbol, '').replace(/[$€£¥₹₩₣\s]/g, '');
  const negative = s.startsWith('-');
  if (negative) s = s.slice(1);
  const match = /^(\d+|\d{1,3}(?:,\d{3})+|\d{1,3}(?:\.\d{3}){2,}|\d{1,3}(?:\.\d{3})+(?=,\d{1,2}$)|(?=[.,]\d))(?:[.,](\d{1,2}))?$/.exec(s);
  if (!match) return null;
  const cents = Number(match[1].replace(/[.,]/g, '') || 0) * 100 + Number((match[2] ?? '').padEnd(2, '0'));
  if (cents > 1e14) return null;
  return negative && cents !== 0 ? -cents : cents;
}

/** Message for a field where parseCurrency returned null. */
export const INVALID_AMOUNT = 'Enter an amount like 1234.56';

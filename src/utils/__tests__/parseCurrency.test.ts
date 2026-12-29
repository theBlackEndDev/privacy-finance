import { describe, it, expect } from 'vitest';
import { parseCurrency } from '../formatCurrency';

describe('parseCurrency', () => {
  it('parses simple dollar string', () => {
    expect(parseCurrency('42.99')).toBe(4299);
  });

  it('strips commas', () => {
    expect(parseCurrency('1,234.56')).toBe(123456);
  });

  it('handles negative values', () => {
    expect(parseCurrency('-10.50')).toBe(-1050);
  });

  it('returns null for anything that is not an amount', () => {
    for (const bad of ['abc', '1e5', 'Rs. 500', '1.2.3', '1,23,4', '12-3', '1.234', '--5', '.', '99999999999999999']) {
      expect(parseCurrency(bad), bad).toBeNull();
    }
  });

  it('returns null for empty string', () => {
    expect(parseCurrency('')).toBeNull();
  });

  it('reads a comma as the decimal point when 1 or 2 digits follow it', () => {
    expect(parseCurrency('35,00')).toBe(3500);
    expect(parseCurrency('1.234,56')).toBe(123456);
    expect(parseCurrency('1,234')).toBe(123400);
    expect(parseCurrency('1,234,567.8')).toBe(123456780);
  });

  it('handles whole numbers, bare decimals and signs around the symbol', () => {
    expect(parseCurrency('600')).toBe(60000);
    expect(parseCurrency('.5')).toBe(50);
    expect(parseCurrency('-$600.00')).toBe(-60000);
    expect(parseCurrency('$-600')).toBe(-60000);
    expect(parseCurrency('0.29')).toBe(29);
  });

  it('strips dollar sign', () => {
    expect(parseCurrency('$99.99')).toBe(9999);
  });
});

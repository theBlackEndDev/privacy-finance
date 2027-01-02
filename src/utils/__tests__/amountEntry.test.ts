import { describe, it, expect } from 'vitest';
import { parseAmountEntry } from '../amountEntry';

describe('parseAmountEntry', () => {
  it.each([
    ['450', 45000],
    ['$1,234.56', 123456],
    ['', 0],
    ['+50', 45000],
    ['-20', 38000],
    ['\u221220', 38000],
    ['+50 + 25 - 10', 46500],
    ['400+50-20', 43000],
    ['400.00 + $1,000', 140000],
    ['+0.10+0.20', 40030],
    ['400.00 + ', 40000],
    ['+', 40000],
    ['-500', -10000],
  ])('reads %j on top of 400.00', (text, cents) => {
    expect(parseAmountEntry(text, 40000)).toBe(cents);
  });

  it.each(['abc', '5++3', '+abc', '400+5x', '--5', '5*2'])('rejects %j', (text) => {
    expect(parseAmountEntry(text, 40000)).toBeNull();
  });
});

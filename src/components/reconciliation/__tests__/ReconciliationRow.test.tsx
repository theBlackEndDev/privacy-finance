import { describe, it, expect } from 'vitest';
import { render } from '@testing-library/react';
import { ReconciliationRow } from '../ReconciliationRow';

function shown(kind: string, amount: number) {
  const item = { transactionId: 't', date: '2026-01-01', payee: 'p', amount, kind, isReconciled: false };
  const { container } = render(<ReconciliationRow item={item} onToggle={() => {}} />);
  return container.firstElementChild!.lastElementChild!.textContent;
}

describe('ReconciliationRow amount sign', () => {
  it.each([
    ['expense', 500, '-$5.00'],
    ['income', 500, '$5.00'],
    ['transfer', -500, '-$5.00'],
    ['transfer', 500, '$5.00'],
  ])('%s %i shows %s', (kind, amount, text) => {
    expect(shown(kind, amount)).toBe(text);
  });
});

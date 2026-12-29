import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { TransactionRow } from '../TransactionRow';
import type { Transaction } from '../../../types';

const transaction = {
  id: '1', date: '2026-01-15', payee: 'Grocer', description: '', amount: 1500, kind: 'expense',
  isCleared: false, isSplit: false, tags: [],
} as unknown as Transaction;

describe('TransactionRow keyboard', () => {
  it.each(['{Enter}', ' '])('is focusable and opens with %j', async (key) => {
    const onClick = vi.fn();
    render(<TransactionRow transaction={transaction} onClick={onClick} />);
    await userEvent.tab();
    expect(screen.getByTestId('tx-row-1')).toHaveFocus();
    await userEvent.keyboard(key);
    expect(onClick).toHaveBeenCalledExactlyOnceWith(transaction);
  });
});

import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { RecurringForm } from '../RecurringForm';
import type { RecurringTransaction } from '../../../types';

vi.mock('../../../context/AccountContext', () => ({
  useAccounts: () => ({
    accounts: [
      { id: 'old', name: 'Old', isArchived: true },
      { id: 'live', name: 'Live', isArchived: false },
    ],
  }),
}));
vi.mock('../../../context/CategoryContext', () => ({
  useCategories: () => ({ categories: [{ id: 'food', name: 'Food', type: 'expense' }] }),
}));

const submit = () => fireEvent.click(screen.getByTestId('recurring-submit-btn'));

describe('RecurringForm', () => {
  it('defaults to the first active account', () => {
    const onSubmit = vi.fn();
    render(<RecurringForm onSubmit={onSubmit} onCancel={() => {}} />);
    fireEvent.change(screen.getByTestId('recurring-amount-input'), { target: { value: '5' } });
    submit();
    expect(onSubmit.mock.calls[0][0].accountId).toBe('live');
  });

  it('sends null when the category and end date are cleared', () => {
    const onSubmit = vi.fn();
    const initial = {
      accountId: 'live', payee: '', description: '', amount: 500, kind: 'expense',
      categoryId: 'food', transferToAccountId: null, frequency: 'monthly',
      startDate: '2026-01-01', endDate: '2026-12-31', autoPost: false, isDebt: false,
    } as RecurringTransaction;
    render(<RecurringForm initial={initial} onSubmit={onSubmit} onCancel={() => {}} />);
    fireEvent.change(screen.getByDisplayValue('Food'), { target: { value: '' } });
    fireEvent.change(screen.getByDisplayValue('2026-12-31'), { target: { value: '' } });
    submit();
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      categoryId: null, endDate: null, transferToAccountId: null,
    });
  });
});

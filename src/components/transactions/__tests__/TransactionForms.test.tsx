import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { TransactionForm } from '../TransactionForm';
import { TransactionEditModal } from '../TransactionEditModal';
import type { Account, Transaction } from '../../../types';

vi.mock('../../ui/Toast', () => ({ useToast: () => vi.fn() }));
vi.mock('../../tags/TagPicker', () => ({ TagPicker: () => null }));
vi.mock('../../splits/SplitEditor', () => ({ SplitEditor: () => null }));

const account = (id: string, isArchived = false) => ({ id, name: id, isArchived }) as Account;

const txn = (kind: Transaction['kind']) =>
  ({ id: 't', kind, amount: 500, date: '2026-01-01', payee: '', description: '', categoryId: null, isSplit: false, tags: [] }) as unknown as Transaction;

const accountSelect = () => screen.getByLabelText('Account') as HTMLSelectElement;

describe('TransactionForm', () => {
  it('offers no transfer in the quick-add kind toggle', () => {
    render(<TransactionForm accounts={[]} categories={[]} onSaved={() => {}} />);
    expect(screen.queryByRole('button', { name: 'transfer' })).not.toBeInTheDocument();
  });

  it('defaults to the first active account, also when accounts load later', () => {
    const { rerender } = render(<TransactionForm accounts={[]} categories={[]} onSaved={() => {}} />);
    rerender(
      <TransactionForm accounts={[account('old', true), account('live')]} categories={[]} onSaved={() => {}} />,
    );
    expect(accountSelect().value).toBe('live');
  });
});

describe('TransactionEditModal kind', () => {
  const kindSelect = () => screen.getByRole('combobox', { name: 'Kind' }) as HTMLSelectElement;
  const options = () => Array.from(kindSelect().options).map((o) => o.value);

  it('is fixed for transfers', () => {
    render(<TransactionEditModal transaction={txn('transfer')} categories={[]} onSaved={() => {}} onClose={() => {}} />);
    expect(kindSelect()).toBeDisabled();
    expect(kindSelect().value).toBe('transfer');
  });

  it('does not offer Transfer for other transactions', () => {
    render(<TransactionEditModal transaction={txn('expense')} categories={[]} onSaved={() => {}} onClose={() => {}} />);
    expect(kindSelect()).toBeEnabled();
    expect(options()).toEqual(['expense', 'income']);
  });
});

import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { RulesPage } from '../RulesPage';
import { RecurringPage } from '../RecurringPage';
import { ImportResultStep } from '../../components/import/ImportResultStep';
import { ToastProvider } from '../../components/ui/Toast';
import { ExchangeRateSettings } from '../../components/settings/ExchangeRateSettings';
import { SplitEditor } from '../../components/splits/SplitEditor';

const mocks = vi.hoisted(() => ({ deleteRule: vi.fn(), deleteRecurring: vi.fn(), rollback: vi.fn(), deleteRate: vi.fn(), deleteSplits: vi.fn() }));

vi.mock('../../api/exchange_rates', () => ({
  exchangeRatesApi: {
    getAll: () => Promise.resolve([{ id: 'e1', fromCurrency: 'USD', toCurrency: 'EUR', rate: 0.9, date: '2026-01-02' }]),
    delete: mocks.deleteRate,
  },
}));
vi.mock('../../api/splits', () => ({
  splitsApi: {
    getAll: () => Promise.resolve([{ categoryId: 'c1', amount: 100, description: '' }]),
    delete: mocks.deleteSplits,
  },
}));

vi.mock('../../api/rules', () => ({
  rulesApi: {
    getAll: () => Promise.resolve([{ id: 'r1', name: 'Netflix', matchField: 'payee', matchType: 'contains', pattern: 'N', isActive: true, applyCount: 0 }]),
    delete: mocks.deleteRule,
  },
}));
vi.mock('../../api/recurring', () => ({
  recurringApi: {
    getAll: () => Promise.resolve([{ id: 'x1', payee: 'Rent', kind: 'expense', amount: 100, frequency: 'monthly', nextDate: '2026-02-01', isActive: true }]),
    delete: mocks.deleteRecurring,
  },
}));
vi.mock('../../api/import', () => ({ importApi: { rollbackImport: mocks.rollback } }));
vi.mock('../../context/CategoryContext', () => ({ useCategories: () => ({ categories: [] }) }));

const cases = [
  {
    what: 'deleting a rule',
    ui: <RulesPage />,
    trigger: 'Delete rule Netflix',
    confirm: 'Delete',
    api: mocks.deleteRule,
    arg: 'r1',
  },
  {
    what: 'deleting a recurring item',
    ui: <RecurringPage />,
    trigger: 'Delete Rent',
    confirm: 'Delete',
    api: mocks.deleteRecurring,
    arg: 'x1',
  },
  {
    what: 'undoing an import',
    ui: <ImportResultStep result={{ batchId: 'b1', imported: 6, matched: 0, duplicates: 0, errors: [] }}
      onViewTransactions={() => {}} onImportAnother={() => {}} />,
    trigger: 'Undo Import',
    confirm: 'Remove Transactions',
    api: mocks.rollback,
    arg: 'b1',
  },
  {
    what: 'deleting an exchange rate',
    ui: <ExchangeRateSettings />,
    trigger: 'Delete rate USD/EUR on 2026-01-02',
    confirm: 'Delete',
    api: mocks.deleteRate,
    arg: 'e1',
  },
  {
    what: 'removing splits',
    ui: <SplitEditor transactionId="t1" parentAmount={100} categories={[]} onSaved={() => {}} />,
    trigger: 'Remove Splits',
    confirm: 'Remove',
    api: mocks.deleteSplits,
    arg: 't1',
  },
];

describe.each(cases)('$what', ({ ui, trigger, confirm, api, arg }) => {
  beforeEach(() => vi.clearAllMocks());

  it('asks first, does nothing on Cancel and runs on confirm', async () => {
    render(<ToastProvider>{ui}</ToastProvider>);
    const button = await screen.findByRole('button', { name: trigger });

    await userEvent.click(button);
    expect(screen.getByTestId('confirm-dialog')).toBeInTheDocument();
    await userEvent.click(screen.getByTestId('confirm-no'));
    expect(screen.queryByTestId('confirm-dialog')).not.toBeInTheDocument();
    expect(api).not.toHaveBeenCalled();

    await userEvent.click(button);
    expect(screen.getByTestId('confirm-yes')).toHaveTextContent(confirm);
    await userEvent.click(screen.getByTestId('confirm-yes'));
    expect(api).toHaveBeenCalledExactlyOnceWith(arg);
  });
});

describe('removing splits inside the transaction form', () => {
  it('does not submit the form from the dialog buttons', async () => {
    const onSubmit = vi.fn((e: React.FormEvent) => e.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <SplitEditor transactionId="t1" parentAmount={100} categories={[]} onSaved={() => {}} />
      </form>,
    );
    const trigger = await screen.findByRole('button', { name: 'Remove Splits' });
    for (const answer of ['confirm-no', 'confirm-yes']) {
      await userEvent.click(trigger);
      await userEvent.click(screen.getByTestId(answer));
    }
    expect(onSubmit).not.toHaveBeenCalled();
  });
});

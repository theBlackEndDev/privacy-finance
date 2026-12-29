import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { TransactionFiltersBar } from '../transactions/TransactionFilters';
import { TransferForm } from '../transactions/TransferForm';
import { RuleForm } from '../rules/RuleForm';
import { ColumnMappingStep } from '../import/ColumnMappingStep';
import { FileSelectStep } from '../import/FileSelectStep';
import { ExportModal } from '../export/ExportModal';
import { AccountForm } from '../accounts/AccountForm';
import { CategoryForm } from '../categories/CategoryForm';
import { CategoryList } from '../categories/CategoryList';
import { GroupForm } from '../categories/GroupForm';
import { ToastProvider } from '../ui/Toast';
import { RecurringList } from '../recurring/RecurringList';
import { ExchangeRateSettings } from '../settings/ExchangeRateSettings';
import { SplitEditor } from '../splits/SplitEditor';
import { ReconciliationWizard } from '../reconciliation/ReconciliationWizard';
import { ReconciliationRow } from '../reconciliation/ReconciliationRow';
import { BudgetGrid } from '../budgets/BudgetGrid';
import { BudgetMonthNav } from '../budgets/BudgetMonthNav';
import { BudgetDetailPanel } from '../budgets/BudgetDetailPanel';
import { SettingsModal } from '../layout/SettingsModal';
import { RulesPage } from '../../views/RulesPage';
import { MonthPicker } from '../ui/MonthPicker';
import type { BudgetCategoryRow, RecurringTransaction } from '../../types';

vi.mock('../../context/AccountContext', () => ({ useAccounts: () => ({ accounts: [] }) }));

vi.mock('../../context/AppContext', () => ({ useApp: () => ({ theme: 'dark', setTheme: () => {} }) }));
vi.mock('../../context/CategoryContext', () => ({ useCategories: () => ({ categories: [] }) }));
vi.mock('../../api/settings', () => ({ settingsApi: { get: () => Promise.resolve(null) } }));
vi.mock('../../api/exchange_rates', () => ({
  exchangeRatesApi: { getAll: () => Promise.resolve([{ id: 'e1', fromCurrency: 'USD', toCurrency: 'EUR', rate: 0.9, date: '2026-01-02' }]) },
}));
vi.mock('../../api/splits', () => ({ splitsApi: { getAll: () => Promise.resolve([]) } }));
vi.mock('../../api/budgets', () => ({ budgetApi: { getCategoryActivity: () => Promise.resolve([]) } }));
vi.mock('../../api/rules', () => ({
  rulesApi: { getAll: () => Promise.resolve([{ id: 'r1', name: 'Netflix', matchField: 'payee', matchType: 'contains', pattern: 'N', isActive: true, applyCount: 0 }]) },
}));
// Not part of these checks.
vi.mock('../encryption/EncryptionSettings', () => ({ EncryptionSettings: () => null }));
vi.mock('../settings/AISearchSettings', () => ({ AISearchSettings: () => null }));

const none = () => {};
const save = async () => {};

const budgetRow: BudgetCategoryRow = {
  itemId: 'i1', categoryId: 'c1', categoryName: 'Food', categoryColor: '#000',
  budgeted: 100, spent: 0, available: 100, rollover: false, rolloverAmount: 0, groupId: 'g', groupName: 'Home',
};
const group = { id: 'g', name: 'Home', sortOrder: 0, createdAt: '', updatedAt: '' };
const recurring = { id: 'x1', payee: 'Rent', kind: 'expense', amount: 100, frequency: 'monthly', nextDate: '2026-02-01', isActive: true } as RecurringTransaction;

describe.each([
  ['TransactionFilters', <TransactionFiltersBar filters={{}} accounts={[]} categories={[]} onChange={none} />],
  ['TransferForm', <TransferForm accounts={[]} onSaved={none} onClose={none} />],
  ['RuleForm', <RuleForm categories={[]} onSubmit={none} onCancel={none} />],
  ['ColumnMappingStep', <ColumnMappingStep headers={['Date', 'Sum']} profiles={[]} onBack={none} onNext={none} onProfilesChange={none} />],
  ['FileSelectStep', <FileSelectStep accounts={[]} onNext={none} />],
  ['ExportModal', <ExportModal onClose={none} />],
  ['AccountForm', <AccountForm onSave={save} onClose={none} />],
  ['CategoryForm', <CategoryForm onSave={save} onClose={none} />],
  ['CategoryList', <CategoryList categories={[]} groups={[group]} onAddGroup={none} onRenameGroup={none} onDeleteGroup={none}
    onAdd={none} onEdit={none} onDelete={none} />, 'Rename group Home', 'Delete group Home', '+ Add Group'],
  ['GroupForm', <GroupForm onSave={save} onClose={none} />],
  ['RecurringList', <RecurringList items={[recurring]} onEdit={none} onDelete={none} onToggleActive={none} />,
    'Pause Rent', 'Edit Rent', 'Delete Rent'],
  ['ExchangeRateSettings', <ExchangeRateSettings />, 'Delete rate USD/EUR on 2026-01-02'],
  ['SplitEditor', <SplitEditor transactionId="t" parentAmount={100} categories={[]} onSaved={none} />, 'Remove split 1'],
  ['ReconciliationWizard', <ReconciliationWizard accountId="a" accountName="A" onClose={none} />],
  ['ReconciliationRow', <ReconciliationRow onToggle={none}
    item={{ transactionId: 't', date: '2026-01-01', payee: 'Shop', amount: 1, kind: 'expense', isReconciled: false }} />],
  ['BudgetGrid', <BudgetGrid items={[budgetRow]} summary={null} onUpdateBudgeted={none} onToggleRollover={none} onSelectCategory={none} />,
    'Food details'],
  ['BudgetMonthNav', <BudgetMonthNav year={2026} month={1} onNavigate={none} onCopy={none} onRollover={none} />,
    'Previous month', 'Next month'],
  ['BudgetDetailPanel', <BudgetDetailPanel row={budgetRow} year={2026} month={1} onClose={none} onUpdateTarget={none} />],
  ['SettingsModal', <SettingsModal onClose={none} />, 'Delete rate USD/EUR on 2026-01-02'],
  ['RulesPage', <RulesPage />, 'Delete rule Netflix'],
  ['MonthPicker', <MonthPicker value="2026-01" onChange={none} />, 'Month: January 2026'],
] as [string, React.ReactElement, ...string[]][])('%s', (_, ui, ...buttons) => {
  it('gives every control and button a name', async () => {
    render(<ToastProvider>{ui}</ToastProvider>);
    for (const name of buttons) {
      expect(await screen.findByRole('button', { name })).toBeInTheDocument();
    }
    for (const control of document.querySelectorAll('input, select, textarea, button')) {
      expect(control, control.outerHTML).toHaveAccessibleName();
    }
    expect(screen.queryAllByRole('button', { name: /^[^\p{L}\p{N}]+$/u })).toEqual([]);
  });
});

it('names the new group input of CategoryForm', async () => {
  render(<CategoryForm onSave={save} onClose={none} groups={[group]} />);
  await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Group' }), '+ New group…');
  expect(screen.getByRole('textbox', { name: 'New group name' })).toBeInTheDocument();
});

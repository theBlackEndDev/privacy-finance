import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { TransactionFiltersBar } from '../transactions/TransactionFilters';
import { TransferForm } from '../transactions/TransferForm';
import { RuleForm } from '../rules/RuleForm';
import { ColumnMappingStep } from '../import/ColumnMappingStep';
import { FileSelectStep } from '../import/FileSelectStep';
import { ExportModal } from '../export/ExportModal';
import { AccountForm } from '../accounts/AccountForm';
import { CategoryForm } from '../categories/CategoryForm';
import { ToastProvider } from '../ui/Toast';

vi.mock('../../context/AccountContext', () => ({ useAccounts: () => ({ accounts: [] }) }));

const none = () => {};
const save = async () => {};

describe.each([
  ['TransactionFilters', <TransactionFiltersBar filters={{}} accounts={[]} categories={[]} onChange={none} />],
  ['TransferForm', <TransferForm accounts={[]} onSaved={none} onClose={none} />],
  ['RuleForm', <RuleForm categories={[]} onSubmit={none} onCancel={none} />],
  ['ColumnMappingStep', <ColumnMappingStep headers={['Date', 'Sum']} profiles={[]} onBack={none} onNext={none} onProfilesChange={none} />],
  ['FileSelectStep', <FileSelectStep accounts={[]} onNext={none} />],
  ['ExportModal', <ExportModal onClose={none} />],
  ['AccountForm', <AccountForm onSave={save} onClose={none} />],
  ['CategoryForm', <CategoryForm onSave={save} onClose={none} />],
])('%s', (_, ui) => {
  it('gives every control and button a name', () => {
    render(<ToastProvider>{ui}</ToastProvider>);
    for (const control of document.querySelectorAll('input, select, textarea, button')) {
      expect(control, control.outerHTML).toHaveAccessibleName();
    }
    expect(screen.queryAllByRole('button', { name: /^[^\p{L}\p{N}]+$/u })).toEqual([]);
  });
});

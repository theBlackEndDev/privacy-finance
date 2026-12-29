import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ReconciliationPage } from '../ReconciliationPage';
import { ToastProvider } from '../../components/ui/Toast';
import { setCurrencySymbol } from '../../utils/formatCurrency';

const getAll = vi.hoisted(() => vi.fn());
vi.mock('../../api/accounts', () => ({ accountsApi: { getAll } }));

describe('ReconciliationPage', () => {
  afterEach(() => setCurrencySymbol('$'));

  it('shows the account type label and the configured currency symbol', async () => {
    setCurrencySymbol('€');
    getAll.mockResolvedValue([{ id: 'a1', name: 'Visa', type: 'credit_card', isArchived: false }]);
    render(<ToastProvider><ReconciliationPage /></ToastProvider>);

    expect(await screen.findByText('Credit Card')).toBeInTheDocument();
    await userEvent.click(screen.getByTestId('recon-account-a1'));
    expect(screen.getByLabelText('Statement Balance (€)')).toBeInTheDocument();
  });

  it('shows an empty state when there are no open accounts', async () => {
    getAll.mockResolvedValue([{ id: 'a1', name: 'Old', type: 'cash', isArchived: true }]);
    render(<ToastProvider><ReconciliationPage /></ToastProvider>);
    expect(await screen.findByText('No accounts to reconcile')).toBeInTheDocument();
  });
});

import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ImportWizard } from '../ImportWizard';
import { ToastProvider } from '../../ui/Toast';
import type { Account } from '../../../types';

vi.mock('../../../api/import', () => ({
  importApi: {
    getImportProfiles: () => Promise.resolve([]),
    previewCsv: () => Promise.reject('not a text file'),
  },
}));

describe('ImportWizard', () => {
  it('shows why a file could not be read on step 1', async () => {
    render(
      <ToastProvider>
        <ImportWizard accounts={[{ id: 'a1', name: 'Checking' } as Account]} onNavigateToTransactions={() => {}} />
      </ToastProvider>,
    );
    await userEvent.click(screen.getByRole('button', { name: 'Browse…' }));
    await userEvent.click(screen.getByRole('button', { name: 'Preview →' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not read file: not a text file');
    expect(screen.getByLabelText('Import into Account')).toBeInTheDocument();
  });
});

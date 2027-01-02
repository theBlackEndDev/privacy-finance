import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ImportResultStep } from '../ImportResultStep';
import { ToastProvider } from '../../ui/Toast';

const show = (matched: number) => render(
  <ToastProvider>
    <ImportResultStep
      result={{ batchId: 'b', imported: 5, matched, duplicates: 0, errors: [] }}
      onViewTransactions={() => {}}
      onImportAnother={() => {}}
    />
  </ToastProvider>,
);

describe('ImportResultStep', () => {
  it('reports payments matched to recurring bills and says Undo keeps them', async () => {
    show(1);
    expect(screen.getByTestId('import-result-summary')).toHaveTextContent('5Imported1Matched to bills0Duplicates');
    expect(screen.getByText(/only counted once/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Undo Import' }));
    expect(screen.getByText(/recurring bills it matched will stay/)).toBeInTheDocument();
  });

  it('leaves bills out when none matched', () => {
    show(0);
    expect(screen.queryByText('Matched to bills')).not.toBeInTheDocument();
  });
});

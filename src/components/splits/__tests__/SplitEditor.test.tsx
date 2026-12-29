import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { SplitEditor } from '../SplitEditor';

vi.mock('../../../api/splits', () => ({
  splitsApi: {
    getAll: () => Promise.resolve([
      { categoryId: '', amount: 400, description: 'first' },
      { categoryId: '', amount: 600, description: 'second' },
    ]),
    delete: () => Promise.resolve(),
  },
}));

describe('SplitEditor', () => {
  it('goes back to one new full-amount row after removing splits', async () => {
    render(<SplitEditor transactionId="t1" parentAmount={1000} categories={[]} onSaved={() => {}} />);
    await userEvent.click(await screen.findByRole('button', { name: 'Remove Splits' }));
    await userEvent.click(screen.getByTestId('confirm-yes'));

    expect(screen.getAllByRole('group')).toHaveLength(1);
    expect(screen.getByLabelText('Amount for split 1')).toHaveValue('10.00');
    expect(screen.getByLabelText('Description for split 1')).toHaveValue('');
    expect(screen.queryByRole('button', { name: 'Remove Splits' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Save Splits' })).toBeInTheDocument();
  });
});

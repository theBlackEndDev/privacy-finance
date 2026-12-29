import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { AccountList } from '../AccountList';
import type { Account } from '../../../types';

vi.mock('../../../api/dashboard', () => ({
  dashboardApi: { getAccountBalances: () => Promise.resolve([]) },
}));

const account = { id: 'a1', name: 'Checking', type: 'checking', openingBalance: 0, isArchived: false } as Account;

function setup() {
  const handlers = { onAdd: vi.fn(), onEdit: vi.fn(), onDelete: vi.fn(), onClickAccount: vi.fn() };
  render(<AccountList accounts={[account]} {...handlers} />);
  return handlers;
}

describe('AccountList keyboard', () => {
  it.each(['Edit', 'Delete'] as const)('Enter and Space on %s do not open the account', async (name) => {
    const handlers = setup();
    screen.getByRole('button', { name }).focus();
    await userEvent.keyboard('{Enter}');
    await userEvent.keyboard(' ');
    expect(handlers[`on${name}`]).toHaveBeenCalledTimes(2);
    expect(handlers.onClickAccount).not.toHaveBeenCalled();
  });

  it('still opens the account with Enter on the row', async () => {
    const handlers = setup();
    screen.getByTestId('account-row-a1').focus();
    await userEvent.keyboard('{Enter}');
    expect(handlers.onClickAccount).toHaveBeenCalledWith(account);
  });
});

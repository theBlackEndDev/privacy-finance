import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import { AccountBalances } from '../AccountBalances';

const balance = (accountId: string, cents: number, isArchived = false) =>
  ({ accountId, accountName: accountId, accountType: 'cash', balance: cents, isArchived });

describe('AccountBalances', () => {
  it('leaves archived accounts out of the list and net worth', () => {
    render(<AccountBalances balances={[balance('a', 100), balance('b', 200), balance('gone', 900, true)]} />);
    expect(screen.queryByText('gone')).not.toBeInTheDocument();
    expect(screen.getByText('Net Worth').nextElementSibling).toHaveTextContent('$3.00');
  });
});

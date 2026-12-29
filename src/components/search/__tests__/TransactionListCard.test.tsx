import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import { TransactionListCard } from '../cards/TransactionListCard';
import { BudgetStatusCard } from '../cards/BudgetStatusCard';

const tx = (id: string, kind: string, amount: number) => ({
  id, kind, amount, date: '2026-01-01', payee: id,
});

describe('TransactionListCard', () => {
  it('signs amounts by kind and does not add income to expenses', () => {
    render(
      <TransactionListCard
        data={{
          type: 'transactionList',
          label: 'Matching transactions',
          transactions: [tx('a', 'expense', 3000), tx('b', 'income', 9000)],
          total: 3000,
          count: 2,
          spent: 3000,
          received: 9000,
        }}
      />,
    );
    expect(screen.getByText('-$30.00')).toBeInTheDocument();
    expect(screen.getByText('+$90.00')).toBeInTheDocument();
    expect(screen.getByText('2 transactions — Spent: $30.00 · Received: $90.00')).toBeInTheDocument();
  });

  it('shows totals over all matches and says only the first 20 are listed', () => {
    const rows = Array.from({ length: 20 }, (_, i) => tx(`row${i}`, 'expense', 100));
    render(
      <TransactionListCard
        data={{
          type: 'transactionList',
          label: 'Matching transactions',
          transactions: rows,
          total: 2500,
          count: 25,
          spent: 2500,
          received: 0,
        }}
      />,
    );
    expect(screen.getByText('row19')).toBeInTheDocument();
    expect(screen.getByText('25 transactions — Total: $25.00')).toBeInTheDocument();
    expect(screen.getByText('Only the first 20 are listed.')).toBeInTheDocument();
  });

  it('shows recurring rows as money out with a monthly total', () => {
    render(
      <TransactionListCard
        data={{ type: 'transactionList', label: 'Active Subscriptions', transactions: [tx('a', 'recurring', 1200)], total: 5200, spent: 0, received: 0, count: 1 }}
      />,
    );
    expect(screen.getByText('-$12.00')).toBeInTheDocument();
    expect(screen.getByText('1 transactions — Monthly total: $52.00')).toBeInTheDocument();
  });
});

describe('BudgetStatusCard', () => {
  it('counts rollover in the limit', () => {
    render(
      <BudgetStatusCard
        data={{
          type: 'budgetStatus',
          periodLabel: 'This month',
          items: [{ categoryName: 'Food', color: '#000', budgeted: 10000, spent: 12000, available: 3000 }],
        }}
      />,
    );
    expect(screen.getByText('$120.00 / $150.00')).toBeInTheDocument();
  });
});

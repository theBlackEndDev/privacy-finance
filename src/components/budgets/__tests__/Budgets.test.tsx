import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import { BudgetCategoryRow } from '../BudgetCategoryRow';
import { BudgetGrid } from '../BudgetGrid';
import type { BudgetCategoryRow as RowData, BudgetSummary } from '../../../types';

const row: RowData = {
  itemId: 'i1', categoryId: 'c1', categoryName: 'Food', categoryColor: '#000',
  budgeted: 10000, spent: 5000, available: 15000, rollover: true, rolloverAmount: 10000,
};

describe('budgets', () => {
  it('measures progress against budgeted plus rollover', () => {
    render(<BudgetCategoryRow row={row} onUpdateBudgeted={() => {}} onToggleRollover={() => {}} />);
    const fill = screen.getByTestId('budget-progress-i1').firstElementChild?.firstElementChild;
    expect(fill).toHaveStyle({ width: '25%' });
  });

  it('shows uncategorized spending so the rows add up to Totals', () => {
    const summary: BudgetSummary = {
      totalBudgeted: 10000, totalSpent: 5700, totalAvailable: 14300, totalIncome: 0, toBeBudgeted: -10000,
    };
    render(<BudgetGrid items={[row]} summary={summary} onUpdateBudgeted={() => {}} onToggleRollover={() => {}} />);
    const line = screen.getByText('Uncategorized').closest('[role="row"]');
    expect(line).toHaveTextContent('$7.00');
    expect(line).toHaveTextContent('-$7.00');
  });
});

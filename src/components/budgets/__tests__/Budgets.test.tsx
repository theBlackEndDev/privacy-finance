import { useState } from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { BudgetCategoryRow } from '../BudgetCategoryRow';
import { BudgetDetailPanel } from '../BudgetDetailPanel';
import { BudgetGrid } from '../BudgetGrid';
import type { BudgetCategoryRow as RowData, BudgetSummary } from '../../../types';

const row: RowData = {
  itemId: 'i1', categoryId: 'c1', categoryName: 'Food', categoryColor: '#000',
  budgeted: 10000, spent: 5000, available: 15000, rollover: true, rolloverAmount: 10000,
};

vi.mock('../../../api/budgets', () => ({ budgetApi: { getCategoryActivity: () => Promise.resolve([]) } }));

const none = () => {};

function GridWithPanel({ items }: { items: RowData[] }) {
  const [selected, setSelected] = useState<RowData | null>(null);
  return (
    <>
      <BudgetGrid items={items} summary={null} onUpdateBudgeted={none} onToggleRollover={none} onSelectCategory={setSelected} />
      {selected && (
        <BudgetDetailPanel row={selected} year={2026} month={1} onClose={() => setSelected(null)} onUpdateTarget={none} />
      )}
    </>
  );
}

describe('budget keyboard access', () => {
  beforeEach(() => localStorage.clear());

  it('collapses and expands a group from the keyboard', async () => {
    render(<GridWithPanel items={[{ ...row, groupId: 'g', groupName: 'Home' }]} />);
    const toggle = screen.getByRole('button', { name: 'Home' });
    expect(toggle).toHaveAttribute('aria-expanded', 'true');

    toggle.focus();
    await userEvent.keyboard('{Enter}');
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(screen.queryByRole('button', { name: 'Food details' })).not.toBeInTheDocument();
    await userEvent.keyboard(' ');
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
  });

  it.each([
    ['grouped', { ...row, groupId: 'g', groupName: 'Home' }],
    ['ungrouped', row],
  ])('opens a %s category as a modal dialog, traps focus and returns it on Escape', async (_, item) => {
    render(<GridWithPanel items={[item]} />);
    const opener = screen.getByRole('button', { name: 'Food details' });
    opener.focus();
    await userEvent.keyboard('{Enter}');

    const panel = screen.getByRole('dialog', { name: 'Food details' });
    expect(panel).toHaveAttribute('aria-modal', 'true');
    expect(panel).toHaveFocus();

    const close = screen.getByRole('button', { name: 'Close panel' });
    const target = screen.getByLabelText('Monthly target for Food');
    for (const expected of [close, target, close]) {
      await userEvent.tab();
      expect(expected).toHaveFocus();
    }
    await userEvent.tab({ shift: true });
    expect(target).toHaveFocus();

    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it('puts inputs inside cells instead of giving them the cell role', () => {
    render(<GridWithPanel items={[row]} />);
    for (const input of document.querySelectorAll('input')) {
      expect(input).not.toHaveAttribute('role');
      expect(input.parentElement).toHaveAttribute('role', 'cell');
    }
  });
});

describe('closing the budget panel', () => {
  // fireEvent does not move focus, like a click that leaves the input unblurred.
  const ways: [string, () => unknown][] = [
    ['Escape', () => userEvent.keyboard('{Escape}')],
    ['the close button', () => userEvent.click(screen.getByRole('button', { name: 'Close panel' }))],
    ['the backdrop', () => userEvent.click(screen.getByRole('dialog').previousElementSibling!)],
    ['a close click without blur', () => fireEvent.click(screen.getByRole('button', { name: 'Close panel' }))],
    ['a backdrop click without blur', () => fireEvent.click(screen.getByRole('dialog').previousElementSibling!)],
  ];

  function Panel({ onUpdateTarget }: { onUpdateTarget: (id: string, value: number | null) => void }) {
    const [open, setOpen] = useState(true);
    return open ? (
      <BudgetDetailPanel row={row} year={2026} month={1} onClose={() => setOpen(false)} onUpdateTarget={onUpdateTarget} />
    ) : null;
  }

  it.each(ways)('saves a typed target exactly once through %s', async (_, close) => {
    const save = vi.fn();
    render(<Panel onUpdateTarget={save} />);
    await userEvent.type(screen.getByLabelText('Monthly target for Food'), '25');
    await close();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(save).toHaveBeenCalledExactlyOnceWith('i1', 2500);
  });

  it.each(ways)('does not save invalid input through %s', async (_, close) => {
    const save = vi.fn();
    render(<Panel onUpdateTarget={save} />);
    await userEvent.type(screen.getByLabelText('Monthly target for Food'), 'abc');
    await close();
    expect(save).not.toHaveBeenCalled();
  });
});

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

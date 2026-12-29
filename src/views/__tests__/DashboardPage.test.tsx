import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { DashboardPage } from '../DashboardPage';

const load = vi.hoisted(() => vi.fn());
vi.mock('../../api/dashboard', () => ({
  dashboardApi: {
    getDashboardData: load,
    getMonthlyTrend: () => Promise.resolve([]),
    getAccountBalances: () => Promise.resolve([]),
  },
}));
vi.mock('../../api/transactions', () => ({
  transactionsApi: { getAll: () => Promise.resolve({ items: [] }) },
}));

describe('DashboardPage month picker', () => {
  it('stays mounted and focused while the chosen month loads', async () => {
    load.mockResolvedValue({ income: 0, expense: 0, net: 0, byCategory: [] });
    render(<DashboardPage />);
    await screen.findByTestId('dashboard-summary');
    const picker = screen.getByTestId('dashboard-month');
    await userEvent.click(picker);

    load.mockReturnValue(new Promise(() => {}));
    const other = picker.textContent?.startsWith('January') ? 'February' : 'January';
    await userEvent.click(screen.getByRole('button', { name: other }));

    expect(screen.getByRole('status', { name: 'Loading' })).toBeInTheDocument();
    expect(screen.getByTestId('dashboard-month')).toBe(picker);
    expect(picker).toHaveFocus();
    expect(load).toHaveBeenLastCalledWith(expect.stringMatching(/^\d{4}-0[12]$/));
  });
});

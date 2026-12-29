import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import { IncomeExpenseReport } from '../IncomeExpenseReport';
import { CategorySpendingReport } from '../CategorySpendingReport';
import { CashFlowReport } from '../CashFlowReport';
import { NetWorthReport } from '../NetWorthReport';
import { TagSpendingReport } from '../TagSpendingReport';
import { PayeeSpendingReport } from '../PayeeSpendingReport';
import { convertToCsv } from '../ReportExportButton';

const load = vi.hoisted(() => vi.fn());
vi.mock('../../../api/reports', () => ({
  reportsApi: {
    getIncomeExpense: load, getCategorySpending: load, getCashFlow: load,
    getNetWorth: load, getTagSpending: load, getPayeeSpending: load,
  },
}));

describe.each([
  ['IncomeExpenseReport', IncomeExpenseReport, { months: [] }],
  ['CategorySpendingReport', CategorySpendingReport, []],
  ['CashFlowReport', CashFlowReport, []],
  ['NetWorthReport', NetWorthReport, []],
  ['TagSpendingReport', TagSpendingReport, []],
  ['PayeeSpendingReport', PayeeSpendingReport, []],
] as const)('%s', (_, Report, empty) => {
  beforeEach(() => { load.mockReset(); });
  const ui = () => <Report startDate="2026-01-01" endDate="2026-01-31" />;

  it('shows a spinner, not "No data", while loading', async () => {
    let resolve!: (v: unknown) => void;
    load.mockReturnValue(new Promise((r) => { resolve = r; }));
    render(ui());
    expect(screen.getByRole('status', { name: 'Loading' })).toBeInTheDocument();
    expect(screen.queryByText(/^No /)).not.toBeInTheDocument();

    resolve(empty);
    expect(await screen.findByText(/^No /)).toBeInTheDocument();
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
  });

  it('shows the error, not "No data", after a failure', async () => {
    load.mockRejectedValue('db locked');
    render(ui());
    expect(await screen.findByRole('alert')).toHaveTextContent(/^Failed to load .*: db locked$/);
    expect(screen.queryByText(/^No /)).not.toBeInTheDocument();
  });
});

describe('report CSV export', () => {
  it('writes amounts in dollars and leaves counts and percentages alone', () => {
    expect(convertToCsv([{ payee: 'Shop', total: -123456, count: 200, percentage: 12.5 }]))
      .toBe('payee,total,count,percentage\nShop,-1234.56,200,12.5');
  });

  it('gives each Net Worth account its own column', () => {
    const account = (accountName: string, balance: number) => ({ accountId: accountName, accountName, balance });
    expect(convertToCsv([
      { month: '2026-01', total: 300, accounts: [account('Cash', 100), account('total', 200)] },
      { month: '2026-02', total: 50, accounts: [account('Cash', 50)] },
    ])).toBe('month,total,Cash,total (2)\n2026-01,3.00,1.00,2.00\n2026-02,0.50,0.50,');
  });

  it('quotes line breaks and disarms formulas in text cells and headers', () => {
    expect(convertToCsv([
      { payee: 'two\nlines', total: 0 },
      { payee: 'cr\rhere', total: 0 },
      { payee: '=1+1', total: 0 },
      { payee: '+x', total: 0 },
      { payee: '-x', total: 0 },
      { payee: '@x,"y"', total: 0 },
    ])).toBe('payee,total\n"two\nlines",0.00\n"cr\rhere",0.00\n\'=1+1,0.00\n\'+x,0.00\n\'-x,0.00\n"\'@x,""y""",0.00');
    expect(convertToCsv([{ month: '2026-01', total: 0, accounts: [{ accountName: '=A', balance: -1 }] }]))
      .toBe("month,total,'=A\n2026-01,0.00,-0.01");
  });
});

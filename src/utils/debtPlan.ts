import type { Debt } from '../types';

export type Strategy = 'snowball' | 'avalanche' | 'minimums';

export interface PlanResult {
  /** Amount paid each month until everything is paid off. */
  monthlyTotal: number;
  /** Months from now until every debt is at zero. Null when that never happens. */
  months: number | null;
  /** Same, ignoring mortgages. */
  monthsBeforeMortgage: number | null;
  totalInterest: number | null;
  /** Month index in which each debt reaches zero for good. */
  clearedIn: Record<string, number>;
  /** Payment per debt for each month. Index 0 is the current month. */
  payments: Record<string, number>[];
}

const MAX_MONTHS = 1200;

/** "2026-12" + 1 → "2027-01" */
export function addMonths(month: string, count: number): string {
  const [y, m] = month.split('-').map(Number);
  const total = y * 12 + (m - 1) + count;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, '0')}`;
}

function aprIn(debt: Debt, month: string): number {
  const onPromo = debt.promoAprMilli !== null && debt.promoEndDate !== null
    && month <= debt.promoEndDate.slice(0, 7);
  return onPromo ? debt.promoAprMilli! : debt.aprMilli;
}

/**
 * Projects a payoff plan month by month. Each month the payments go out first,
 * then interest and new charges are added to what is left.
 *
 * Snowball and avalanche pay a fixed total: every minimum, then everything left
 * over to one debt at a time. Mortgages always come last. "minimums" pays only
 * the minimums and never moves a finished debt's payment to another debt.
 */
export function buildPlan(debts: Debt[], extra: number, strategy: Strategy, startMonth: string): PlanResult {
  const rollsOver = strategy !== 'minimums';
  const monthlyTotal = debts.reduce(
    (sum, d) => sum + (rollsOver ? Math.max(d.minPayment, d.basePayment) : d.minPayment),
    rollsOver ? extra : 0,
  );

  // Start from the balance before this month's payments, so the plan for this
  // month doesn't change as those payments are recorded.
  const balance: Record<string, number> = {};
  for (const d of debts) balance[d.id] = Math.max(0, d.balance + d.paidInBalance);

  // Once everything is at zero, new charges must still fit in the payments.
  const staysPaid = rollsOver
    ? debts.reduce((sum, d) => sum + d.monthlyCharges, 0) <= monthlyTotal
    : debts.every((d) => d.monthlyCharges <= d.minPayment);

  const clearedIn: Record<string, number> = {};
  const payments: Record<string, number>[] = [];
  let totalInterest = 0;

  for (let i = 0; i < MAX_MONTHS; i++) {
    const month = addMonths(startMonth, i);
    const paid: Record<string, number> = {};
    let left = monthlyTotal;

    for (const d of debts) {
      const due = i === 0 ? Math.max(d.minPayment, d.paidThisMonth) : d.minPayment;
      paid[d.id] = Math.min(balance[d.id], due);
      // Money already paid this month is spent, even beyond what was owed.
      left -= i === 0 ? Math.max(paid[d.id], d.paidThisMonth) : paid[d.id];
    }

    if (rollsOver) {
      // New charges on cards that are already paid off, then the plan, then mortgages.
      const group = (d: Debt) => (d.id in clearedIn ? 0 : d.kind === 'mortgage' ? 2 : 1);
      const order = [...debts].sort((a, b) => {
        const bySize = balance[a.id] - balance[b.id];
        const byRate = aprIn(b, month) - aprIn(a, month);
        return group(a) - group(b) || (strategy === 'snowball' ? bySize || byRate : byRate || bySize);
      });
      for (const d of order) {
        const more = Math.min(balance[d.id] - paid[d.id], Math.max(0, left));
        paid[d.id] += more;
        left -= more;
      }
    }

    payments.push(paid);
    let done = staysPaid;
    for (const d of debts) {
      balance[d.id] -= paid[d.id];
      if (balance[d.id] > 0) {
        done = false;
        delete clearedIn[d.id];
      }
      else if (!(d.id in clearedIn)) clearedIn[d.id] = i;
    }
    if (done) {
      const others = debts.filter((d) => d.kind !== 'mortgage').map((d) => clearedIn[d.id]);
      return {
        monthlyTotal, months: i, totalInterest, clearedIn, payments,
        monthsBeforeMortgage: others.length ? Math.max(...others) : null,
      };
    }

    for (const d of debts) {
      const interest = Math.round((balance[d.id] * aprIn(d, month)) / 100_000 / 12);
      totalInterest += interest;
      balance[d.id] += interest + d.monthlyCharges;
    }
  }

  const others = debts.filter((d) => d.kind !== 'mortgage');
  const othersClear = others.length > 0 && others.every((d) => d.id in clearedIn);
  return {
    monthlyTotal, months: null, totalInterest: null, clearedIn, payments,
    monthsBeforeMortgage: othersClear ? Math.max(...others.map((d) => clearedIn[d.id])) : null,
  };
}

/** The largest payment a debt gets and the first month it gets it. */
export function peakPayment(plan: PlanResult, debtId: string): { amount: number; monthIndex: number } {
  let peak = { amount: 0, monthIndex: 0 };
  plan.payments.forEach((p, monthIndex) => {
    if (p[debtId] > peak.amount) peak = { amount: p[debtId], monthIndex };
  });
  return peak;
}

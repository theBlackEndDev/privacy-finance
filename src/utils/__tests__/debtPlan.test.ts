import { describe, it, expect } from 'vitest';
import type { Debt } from '../../types';
import { addMonths, buildPlan, peakPayment } from '../debtPlan';

function debt(id: string, balance: number, minPayment: number, over: Partial<Debt> = {}): Debt {
  return {
    id, name: id, kind: 'credit_card', accountId: null, payee: null, balance, balanceDate: '2027-01-01',
    aprMilli: 0, minPayment, basePayment: minPayment, monthlyCharges: 0, promoAprMilli: null,
    promoEndDate: null, paidThisMonth: 0, paidInBalance: 0, ...over,
  };
}

const START = '2027-01';

describe('addMonths', () => {
  it('crosses years', () => {
    expect(addMonths('2026-12', 1)).toBe('2027-01');
    expect(addMonths('2026-12', 25)).toBe('2029-01');
    expect(addMonths('2027-01', 0)).toBe('2027-01');
  });
});

describe('buildPlan', () => {
  it('rolls a finished payment into the next debt and then the mortgage', () => {
    const debts = [
      debt('house', 1_000_000, 100_000, { kind: 'mortgage' }),
      debt('big', 100_000, 10_000),
      debt('small', 40_000, 20_000),
    ];
    const plan = buildPlan(debts, 0, 'snowball', START);
    expect(plan.monthlyTotal).toBe(130_000);
    expect(plan.payments[0]).toEqual({ house: 100_000, big: 10_000, small: 20_000 });
    expect(plan.clearedIn.small).toBe(1);
    // small's $200 joins big's $100.
    expect(plan.payments[2]).toEqual({ house: 100_000, big: 30_000, small: 0 });
    // Everything reaches the mortgage once the cards are gone.
    expect(peakPayment(plan, 'house')).toEqual({ amount: 130_000, monthIndex: 5 });
    expect(plan.monthsBeforeMortgage).toBe(4);
    // Every month but the last pays the full total.
    for (const p of plan.payments.slice(0, -1)) {
      expect(Object.values(p).reduce((a, b) => a + b, 0)).toBe(130_000);
    }
  });

  it('keeps the total when a minimum drops or a debt is already paid off', () => {
    const debts = [
      debt('done', 0, 20_000),
      debt('card', 100_000, 5_000, { basePayment: 10_000 }),
    ];
    const plan = buildPlan(debts, 5_000, 'snowball', START);
    expect(plan.monthlyTotal).toBe(35_000);
    expect(plan.payments[0].card).toBe(35_000);
  });

  it('charges monthly interest on what is left after the payment', () => {
    // $100 left at 1% a month adds $1.
    const plan = buildPlan([debt('card', 110_000, 100_000, { aprMilli: 12_000 })], 0, 'snowball', START);
    expect(plan.payments).toEqual([{ card: 100_000 }, { card: 10_100 }]);
    expect(plan.totalInterest).toBe(100);
  });

  it('snowball targets the smallest balance and avalanche the highest rate', () => {
    const debts = [
      debt('small', 50_000, 2_000, { aprMilli: 5_000 }),
      debt('costly', 500_000, 10_000, { aprMilli: 29_000 }),
    ];
    const snowball = buildPlan(debts, 20_000, 'snowball', START);
    const avalanche = buildPlan(debts, 20_000, 'avalanche', START);
    expect(snowball.payments[0]).toEqual({ small: 22_000, costly: 10_000 });
    expect(avalanche.payments[0]).toEqual({ small: 2_000, costly: 30_000 });
    expect(avalanche.totalInterest!).toBeLessThan(snowball.totalInterest!);
  });

  it('pays the mortgage last even when its rate is highest', () => {
    const debts = [
      debt('house', 900_000, 10_000, { kind: 'mortgage', aprMilli: 7_000 }),
      debt('car', 100_000, 10_000, { kind: 'car_loan', aprMilli: 3_000 }),
    ];
    expect(buildPlan(debts, 5_000, 'avalanche', START).payments[0]).toEqual({ house: 10_000, car: 15_000 });
  });

  it('uses the promo rate through its end month', () => {
    const promo = debt('card', 100_000, 10_000, {
      aprMilli: 24_000, promoAprMilli: 0, promoEndDate: '2027-02-10',
    });
    const plan = buildPlan([promo], 0, 'snowball', START);
    const never = buildPlan([{ ...promo, promoEndDate: '2030-01-01' }], 0, 'snowball', START);
    expect(never.totalInterest).toBe(0);
    // Free in Jan and Feb. March: $700 left at 2% = $14.
    expect(plan.totalInterest).toBeGreaterThanOrEqual(1_400);
  });

  it('gives the same plan for this month before and after a payment is recorded', () => {
    const before = [debt('a', 100_000, 10_000), debt('b', 200_000, 10_000)];
    const after = [
      debt('a', 85_000, 10_000, { paidThisMonth: 15_000, paidInBalance: 15_000 }),
      debt('b', 200_000, 10_000),
    ];
    const extra = 5_000;
    expect(buildPlan(after, extra, 'snowball', START)).toEqual(buildPlan(before, extra, 'snowball', START));
  });

  it('counts a bigger payment than planned', () => {
    const plan = buildPlan(
      [debt('a', 50_000, 10_000, { paidThisMonth: 50_000, paidInBalance: 50_000 })], 0, 'snowball', START,
    );
    expect(plan.payments[0].a).toBe(50_000);
    expect(plan.payments[1].a).toBe(10_000);
  });

  it('takes new charges on a paid-off card out of the monthly total', () => {
    const debts = [
      debt('used', 10_000, 10_000, { monthlyCharges: 3_000 }),
      debt('loan', 100_000, 10_000, { kind: 'personal_loan' }),
    ];
    const plan = buildPlan(debts, 0, 'snowball', START);
    expect(plan.clearedIn.used).toBe(0);
    expect(plan.payments[1]).toEqual({ used: 3_000, loan: 17_000 });
  });

  it('reports a plan that never finishes', () => {
    const plan = buildPlan([debt('card', 1_000_000, 5_000, { aprMilli: 25_000 })], 0, 'minimums', START);
    expect(plan.months).toBeNull();
    expect(plan.totalInterest).toBeNull();
  });

  it('never calls a card paid off when new charges outgrow the payments', () => {
    const card = debt('card', 10_000, 10_000, { monthlyCharges: 20_000, aprMilli: 20_000 });
    const plan = buildPlan([card, debt('house', 500_000, 10_000, { kind: 'mortgage' })], 0, 'snowball', START);
    expect(plan.months).toBeNull();
    expect(plan.monthsBeforeMortgage).toBeNull();
    expect(plan.clearedIn).not.toHaveProperty('card');
    // The same card is fine when the monthly total covers the charges.
    expect(buildPlan([card], 10_000, 'snowball', START).months).toBe(0);
    expect(buildPlan([card], 10_000, 'minimums', START).months).toBeNull();
  });

  it('does not spend an overpayment twice', () => {
    const debts = [
      debt('small', -40_000, 5_000, { paidThisMonth: 50_000, paidInBalance: 50_000 }),
      debt('big', 500_000, 5_000),
    ];
    const plan = buildPlan(debts, 90_000, 'snowball', START);
    expect(plan.monthlyTotal).toBe(100_000);
    expect(plan.payments[0].big).toBe(50_000);
  });

  it('minimums only does not roll payments over', () => {
    const plan = buildPlan([debt('a', 10_000, 10_000), debt('b', 50_000, 10_000)], 9_000, 'minimums', START);
    expect(plan.monthlyTotal).toBe(20_000);
    expect(plan.months).toBe(4);
  });
});

import { useState, useEffect, useCallback, useMemo } from 'react';
import { Debt, DebtInput, DebtSuggestion } from '../types';
import { debtsApi } from '../api/debts';
import { settingsApi } from '../api/settings';
import { DebtForm } from '../components/debts/DebtForm';
import { Button } from '../components/ui/Button';
import { ConfirmDialog } from '../components/ui/ConfirmDialog';
import { EmptyState } from '../components/ui/EmptyState';
import { Input } from '../components/ui/Input';
import { Spinner } from '../components/ui/Spinner';
import { useToast } from '../components/ui/Toast';
import { useConfirmDelete } from '../hooks/useConfirmDelete';
import { addMonths, buildPlan, peakPayment, PlanResult } from '../utils/debtPlan';
import { formatCurrency, parseCurrency, INVALID_AMOUNT } from '../utils/formatCurrency';
import { formatDate, todayISO } from '../utils/formatDate';
import styles from './DebtsPage.module.css';

type Order = 'snowball' | 'avalanche';

const STALE_DAYS = 35;

function monthLabel(month: string): string {
  const [y, m] = month.split('-').map(Number);
  return new Date(y, m - 1, 1).toLocaleDateString('en-US', { month: 'short', year: 'numeric' });
}

function monthCount(n: number): string {
  return `${n} month${n === 1 ? '' : 's'}`;
}

/** One sentence on which order wins, or that they tie. */
function compareOrders(snowball: PlanResult, avalanche: PlanResult): string {
  if (snowball.totalInterest === null || avalanche.totalInterest === null
    || snowball.months === null || avalanche.months === null) {
    return '';
  }
  const interest = snowball.totalInterest - avalanche.totalInterest;
  const months = snowball.months - avalanche.months;
  const name = (avalancheWins: boolean) => (avalancheWins ? 'Highest rate first' : 'Smallest balance first');

  if (interest === 0 && months === 0) return 'Both orders cost the same and finish in the same month.';
  if (interest === 0) return `Both orders cost the same. ${name(months > 0)} finishes ${monthCount(Math.abs(months))} sooner.`;
  const saves = `${name(interest > 0)} saves ${formatCurrency(Math.abs(interest))} in interest`;
  if (months === 0) return `${saves}. Both finish in the same month.`;
  if (months > 0 === interest > 0) return `${saves} and finishes ${monthCount(Math.abs(months))} sooner.`;
  return `${saves}, but ${name(months > 0).toLowerCase()} finishes ${monthCount(Math.abs(months))} sooner.`;
}

export function DebtsPage() {
  const today = todayISO();
  const thisMonth = today.slice(0, 7);
  const toast = useToast();

  const [debts, setDebts] = useState<Debt[]>([]);
  const [suggestions, setSuggestions] = useState<DebtSuggestion[]>([]);
  const [order, setOrder] = useState<Order>('snowball');
  const [extraText, setExtraText] = useState('');
  const [loading, setLoading] = useState(true);
  const [form, setForm] = useState<{ debt?: Debt; suggestion?: DebtSuggestion } | null>(null);

  const load = useCallback(async () => {
    try {
      const [all, suggested] = await Promise.all([
        debtsApi.getAll(thisMonth),
        debtsApi.getSuggestions(thisMonth),
      ]);
      setDebts(all);
      setSuggestions(suggested);
    } catch (err) {
      toast(`Failed to load debts: ${err}`, 'error');
    }
  }, [thisMonth, toast]);

  useEffect(() => {
    Promise.all([
      load(),
      settingsApi.get('debt_order').then((v) => { if (v === 'avalanche') setOrder(v); }),
      settingsApi.get('debt_extra').then((v) => { if (Number(v) > 0) setExtraText((Number(v) / 100).toFixed(2)); }),
    ])
      .catch((err) => toast(`Failed to load debt settings: ${err}`, 'error'))
      .finally(() => setLoading(false));
  }, [load, toast]);

  const parsedExtra = extraText.trim() === '' ? 0 : parseCurrency(extraText);
  const extraIsValid = parsedExtra !== null && parsedExtra >= 0;
  const extra = extraIsValid ? parsedExtra : 0;
  const plans = useMemo(() => ({
    snowball: buildPlan(debts, extra, 'snowball', thisMonth),
    avalanche: buildPlan(debts, extra, 'avalanche', thisMonth),
    minimums: buildPlan(debts, extra, 'minimums', thisMonth),
  }), [debts, extra, thisMonth]);
  const plan = plans[order];

  const removal = useConfirmDelete<Debt>({
    onConfirm: async (debt) => {
      try {
        await debtsApi.delete(debt.id);
        await load();
        toast('Debt removed');
      } catch (err) {
        toast(`Failed to remove debt: ${err}`, 'error');
      }
    },
  });

  function saveSetting(key: string, value: string) {
    settingsApi.set(key, value).catch((err) => toast(`Failed to save: ${err}`, 'error'));
  }

  async function handleSave(input: DebtInput) {
    await debtsApi.save(form?.debt?.id ?? null, input);
    await load();
    toast(form?.debt ? 'Debt updated' : 'Debt added');
  }

  if (loading) return <Spinner />;

  const hasMortgage = debts.some((d) => d.kind === 'mortgage');
  const hasOthers = debts.some((d) => d.kind !== 'mortgage');
  const when = (index: number | null | undefined) =>
    index === null || index === undefined ? 'Never at this rate' : monthLabel(addMonths(thisMonth, index));
  const byPayoff = [...debts].sort((a, b) =>
    (plan.clearedIn[a.id] ?? Infinity) - (plan.clearedIn[b.id] ?? Infinity)
    || Number(a.kind === 'mortgage') - Number(b.kind === 'mortgage')
    || a.balance - b.balance);
  const isStale = (d: Debt) => !d.accountId && d.balance > 0
    && (Date.parse(today) - Date.parse(d.balanceDate)) / 86_400_000 > STALE_DAYS;

  const rows: { key: 'snowball' | 'avalanche' | 'minimums'; label: string; detail: string }[] = [
    { key: 'snowball', label: 'Smallest balance first', detail: 'Snowball' },
    { key: 'avalanche', label: 'Highest rate first', detail: 'Avalanche' },
    { key: 'minimums', label: 'Minimums only', detail: 'No rollover, no extra' },
  ];

  return (
    <div className={styles.page}>
      <div className={styles.header}>
        <Button onClick={() => setForm({})} data-testid="debt-add">+ Add Debt</Button>
      </div>

      {suggestions.length > 0 && (
        <section className={styles.card} data-testid="debt-suggestions">
          <h2>Not in your plan yet</h2>
          <ul className={styles.suggestions}>
            {suggestions.map((s) => (
              <li key={s.accountId ?? s.payee}>
                <span>{s.name}</span>
                <span className={styles.muted}>
                  {s.accountId ? `${formatCurrency(s.balance)} owed` : `${formatCurrency(s.payment)} a month`}
                </span>
                <Button size="sm" variant="ghost" onClick={() => setForm({ suggestion: s })} aria-label={`Add ${s.name}`}>
                  Add
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {debts.length === 0 ? (
        <EmptyState
          title="No debts in your plan"
          description={'Add your cards, loans and mortgage to see what to pay each month. Credit card accounts, recurring bills marked as debt, and transactions tagged "Debt" are suggested here.'}
        />
      ) : (
        <>
          <section className={styles.summary}>
            <div className={styles.stat}>
              <span className={styles.muted}>Pay every month</span>
              <strong data-testid="debt-monthly-total">{formatCurrency(plan.monthlyTotal)}</strong>
              <span className={styles.muted}>
                {formatCurrency(plan.monthlyTotal - extra)} in payments + {formatCurrency(extra)} extra
              </span>
            </div>
            {hasOthers && (
              <div className={styles.stat}>
                <span className={styles.muted}>{hasMortgage ? 'Only the mortgage left' : 'Debt-free'}</span>
                <strong>{when(plan.monthsBeforeMortgage)}</strong>
              </div>
            )}
            {hasMortgage && (
              <div className={styles.stat}>
                <span className={styles.muted}>Mortgage paid off</span>
                <strong>{when(plan.months)}</strong>
              </div>
            )}
            <div className={styles.extra}>
              <Input
                label="Extra per month"
                id="debt-extra"
                inputMode="decimal"
                value={extraText}
                placeholder="0.00"
                onChange={(e) => setExtraText(e.target.value)}
                error={extraIsValid ? undefined : INVALID_AMOUNT}
                onBlur={() => { if (extraIsValid) saveSetting('debt_extra', String(extra)); }}
              />
            </div>
          </section>

          <section className={styles.card}>
            <h2>Payments for {monthLabel(thisMonth)}</h2>
            <div className={styles.scroll}>
              <table className={styles.table}>
                <thead>
                  <tr>
                    <th>Debt</th>
                    <th className={styles.num}>Owed</th>
                    <th className={styles.num}>APR</th>
                    <th className={styles.num}>Pay this month</th>
                    <th>Paid off</th>
                    <th><span className={styles.srOnly}>Actions</span></th>
                  </tr>
                </thead>
                <tbody>
                  {byPayoff.map((d) => {
                    const due = plan.payments[0]?.[d.id] ?? 0;
                    const peak = peakPayment(plan, d.id);
                    const onPromo = d.promoAprMilli !== null && d.promoEndDate !== null
                      && thisMonth <= d.promoEndDate.slice(0, 7);
                    return (
                      <tr key={d.id} data-testid={`debt-row-${d.name}`}>
                        <td>
                          {d.name}
                          {peak.monthIndex > 0 && peak.amount > due && (
                            <div className={styles.note}>
                              Goes up to {formatCurrency(peak.amount)} a month
                              from {monthLabel(addMonths(thisMonth, peak.monthIndex))}
                            </div>
                          )}
                          {isStale(d) && (
                            <div className={styles.warn}>
                              Balance is from {formatDate(d.balanceDate)}. Update it from your statement.
                            </div>
                          )}
                          {d.accountId && d.balance < 0 && (
                            <div className={styles.warn}>
                              This account shows a credit of {formatCurrency(-d.balance)}. If you owe that amount,
                              make the account's opening balance negative.
                            </div>
                          )}
                        </td>
                        <td className={styles.num}>{formatCurrency(Math.max(0, d.balance))}</td>
                        <td className={styles.num}>
                          {(onPromo ? d.promoAprMilli! : d.aprMilli) / 1000}%
                          {onPromo && (
                            <div className={styles.note}>
                              {d.aprMilli / 1000}% after {formatDate(d.promoEndDate!)}
                            </div>
                          )}
                        </td>
                        <td className={styles.num}>
                          <strong>{formatCurrency(due)}</strong>
                          {d.paidThisMonth > 0 && (
                            <div className={styles.note}>{formatCurrency(d.paidThisMonth)} paid so far</div>
                          )}
                        </td>
                        <td className={styles.nowrap}>{d.balance <= 0 ? 'Paid off' : when(plan.clearedIn[d.id])}</td>
                        <td className={styles.actions}>
                          <Button size="sm" variant="ghost" onClick={() => setForm({ debt: d })} aria-label={`Edit ${d.name}`}>Edit</Button>
                          <Button size="sm" variant="ghost" onClick={() => removal.request(d)} aria-label={`Remove ${d.name}`}>Remove</Button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
            <p className={styles.note}>
              This app can't send payments. Make them with your bank or lender.
              Keep paid-off debts in the list so their payments stay in your monthly total.
            </p>
          </section>

          <section className={styles.card}>
            <h2>Payoff order</h2>
            <p className={styles.compare} data-testid="debt-compare">{compareOrders(plans.snowball, plans.avalanche)}</p>
            <div className={styles.scroll}>
              <table className={styles.table}>
                <thead>
                  <tr>
                    <th>Order</th>
                    {hasMortgage && hasOthers && <th>Only the mortgage left</th>}
                    <th>Everything paid off</th>
                    <th className={styles.num}>Total interest</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map(({ key, label, detail }) => (
                    <tr key={key}>
                      <td>
                        {key === 'minimums' ? label : (
                          <label className={styles.radio}>
                            <input
                              type="radio"
                              name="debt-order"
                              checked={order === key}
                              onChange={() => { setOrder(key); saveSetting('debt_order', key); }}
                            />
                            {label}
                          </label>
                        )}
                        <div className={styles.note}>{detail}</div>
                      </td>
                      {hasMortgage && hasOthers && <td>{when(plans[key].monthsBeforeMortgage)}</td>}
                      <td>{when(plans[key].months)}</td>
                      <td className={styles.num}>
                        {plans[key].totalInterest === null ? 'Keeps growing' : formatCurrency(plans[key].totalInterest!)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p className={styles.note}>
              {hasMortgage && 'The mortgage always comes last. '}
              These are estimates. Your lender's interest will differ slightly.
            </p>
          </section>
        </>
      )}

      {form && (
        <DebtForm
          debt={form.debt}
          suggestion={form.suggestion}
          usedAccountIds={debts.flatMap((d) => d.accountId ?? [])}
          onSave={handleSave}
          onClose={() => setForm(null)}
        />
      )}
      {removal.pending && (
        <ConfirmDialog
          title="Remove debt"
          message={`Remove ${removal.pending.name} from your plan? Its ${formatCurrency(Math.max(removal.pending.minPayment, removal.pending.basePayment))} payment leaves your monthly total. Your accounts and transactions aren't changed.`}
          confirmLabel="Remove"
          onConfirm={removal.confirm}
          onCancel={removal.cancel}
        />
      )}
    </div>
  );
}

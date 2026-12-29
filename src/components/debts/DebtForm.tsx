import { useState, FormEvent } from 'react';
import { Debt, DebtInput, DebtKind, DebtSuggestion } from '../../types';
import { useAccounts } from '../../context/AccountContext';
import { parseCurrency, INVALID_AMOUNT } from '../../utils/formatCurrency';
import { todayISO } from '../../utils/formatDate';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { Modal } from '../ui/Modal';
import styles from './DebtForm.module.css';

const KIND_LABELS: Record<DebtKind, string> = {
  credit_card: 'Credit card',
  car_loan: 'Car loan',
  personal_loan: 'Personal or bank loan',
  student_loan: 'Student loan',
  mortgage: 'Mortgage',
  other: 'Other',
};

const toMoney = (cents: number) => (cents / 100).toFixed(2);
const toRate = (milli: number) => String(milli / 1000);

/** "22.99" → 22990. Null when it isn't a rate from 0 to 100. */
function parseRate(value: string): number | null {
  const n = Number(value.replace('%', '').trim() || NaN);
  return n >= 0 && n <= 100 ? Math.round(n * 1000) : null;
}

interface DebtFormProps {
  debt?: Debt;
  suggestion?: DebtSuggestion;
  usedAccountIds: string[];
  onSave: (input: DebtInput) => Promise<void>;
  onClose: () => void;
}

export function DebtForm({ debt, suggestion, usedAccountIds, onSave, onClose }: DebtFormProps) {
  const { accounts } = useAccounts();
  const initial = debt ?? suggestion;

  const [name, setName] = useState(initial?.name ?? '');
  const [kind, setKind] = useState<DebtKind>(initial?.kind ?? 'credit_card');
  const [accountId, setAccountId] = useState(initial?.accountId ?? '');
  const [payee, setPayee] = useState(initial?.payee ?? '');
  const [balance, setBalance] = useState(initial?.balance ? toMoney(initial.balance) : '');
  const [balanceDate, setBalanceDate] = useState(debt?.balanceDate ?? todayISO());
  const [apr, setApr] = useState(debt ? toRate(debt.aprMilli) : '');
  const [minPayment, setMinPayment] = useState(
    debt ? toMoney(debt.minPayment) : suggestion?.payment ? toMoney(suggestion.payment) : '',
  );
  const [basePayment, setBasePayment] = useState(debt ? toMoney(debt.basePayment) : '');
  const [charges, setCharges] = useState(initial?.monthlyCharges ? toMoney(initial.monthlyCharges) : '');
  const [hasPromo, setHasPromo] = useState(debt ? debt.promoAprMilli !== null : false);
  const [promoApr, setPromoApr] = useState(toRate(debt?.promoAprMilli ?? 0));
  const [promoEnd, setPromoEnd] = useState(debt?.promoEndDate ?? '');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  const accountOptions = accounts.filter(
    (a) => a.id === accountId
      || (!a.isArchived && !usedAccountIds.includes(a.id) && (a.type === 'credit_card' || a.type === 'other')),
  );

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const aprMilli = parseRate(apr);
    const promoAprMilli = hasPromo ? parseRate(promoApr) : null;
    if (!name.trim()) return setError('Enter a name.');
    if (aprMilli === null) return setError('Enter an APR from 0 to 100.');
    const amounts = {
      balance: accountId ? 0 : parseCurrency(balance),
      minPayment: parseCurrency(minPayment),
      basePayment: parseCurrency(debt ? basePayment : minPayment),
      monthlyCharges: kind !== 'credit_card' || charges.trim() === '' ? 0 : parseCurrency(charges),
    };
    const isAmount = (n: number | null): n is number => n !== null && n >= 0;
    if (!isAmount(amounts.balance)) return setError(`Balance owed: ${INVALID_AMOUNT}`);
    if (!amounts.minPayment || amounts.minPayment < 0) return setError('Enter the minimum monthly payment.');
    if (!isAmount(amounts.basePayment)) return setError(`Amount in your monthly total: ${INVALID_AMOUNT}`);
    if (!isAmount(amounts.monthlyCharges)) return setError(`New charges per month: ${INVALID_AMOUNT}`);
    if (hasPromo && promoAprMilli === null) return setError('Enter a promotional APR from 0 to 100.');
    if (hasPromo && !promoEnd) return setError('Enter the date the promotional APR ends.');

    setSaving(true);
    try {
      await onSave({
        name: name.trim(),
        kind,
        accountId: accountId || null,
        payee: accountId ? null : payee.trim() || null,
        balance: amounts.balance,
        balanceDate: balanceDate || todayISO(),
        aprMilli,
        minPayment: amounts.minPayment,
        basePayment: amounts.basePayment,
        monthlyCharges: amounts.monthlyCharges,
        promoAprMilli,
        promoEndDate: hasPromo ? promoEnd : null,
      });
      onClose();
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  return (
    <Modal title={debt ? 'Edit Debt' : 'Add Debt'} onClose={onClose}>
      <form className={styles.form} onSubmit={handleSubmit}>
        <Input label="Name" id="debt-name" value={name} onChange={(e) => setName(e.target.value)} autoFocus />

        <div className={styles.row}>
          <div className={styles.field}>
            <label htmlFor="debt-kind">Type</label>
            <select id="debt-kind" value={kind} onChange={(e) => setKind(e.target.value as DebtKind)}>
              {Object.entries(KIND_LABELS).map(([value, label]) => (
                <option key={value} value={value}>{label}</option>
              ))}
            </select>
          </div>
          <div className={styles.field}>
            <label htmlFor="debt-account">Account in this app</label>
            <select id="debt-account" value={accountId} onChange={(e) => setAccountId(e.target.value)}>
              <option value="">None, I'll enter the balance</option>
              {accountOptions.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
            </select>
          </div>
        </div>

        {accountId ? (
          <p className={styles.hint}>The balance and payments come from this account's transactions.</p>
        ) : (
          <>
            <div className={styles.row}>
              <Input
                label="Balance owed" id="debt-balance" inputMode="decimal" value={balance} placeholder="0.00"
                onChange={(e) => { setBalance(e.target.value); setBalanceDate(todayISO()); }}
              />
              <Input
                label="Balance as of" id="debt-balance-date" type="date" value={balanceDate}
                onChange={(e) => setBalanceDate(e.target.value)}
              />
            </div>
            {kind !== 'mortgage' && (
              <div>
                <Input
                  label="Payee on your transactions (optional)" id="debt-payee" value={payee}
                  onChange={(e) => setPayee(e.target.value)}
                />
                <p className={styles.hint}>Expenses to this payee count as payments on this debt.</p>
              </div>
            )}
          </>
        )}

        <div className={styles.row}>
          <Input
            label="APR (%)" id="debt-apr" inputMode="decimal" value={apr} placeholder="22.99"
            onChange={(e) => setApr(e.target.value)}
          />
          <Input
            label="Minimum monthly payment" id="debt-min" inputMode="decimal" value={minPayment} placeholder="0.00"
            onChange={(e) => setMinPayment(e.target.value)}
          />
        </div>
        {kind === 'mortgage' && (
          <p className={styles.hint}>Enter principal and interest only. Leave out escrow for taxes and insurance.</p>
        )}

        {debt && (
          <div>
            <Input
              label="Amount in your monthly total" id="debt-base" inputMode="decimal" value={basePayment}
              onChange={(e) => setBasePayment(e.target.value)}
            />
            <p className={styles.hint}>
              This is the payment that moves to the next debt. Leave it alone when your minimum drops.
            </p>
          </div>
        )}

        {kind === 'credit_card' && (
          <div>
            <Input
              label="New charges per month" id="debt-charges" inputMode="decimal" value={charges} placeholder="0.00"
              onChange={(e) => setCharges(e.target.value)}
            />
            <p className={styles.hint}>
              Used to project payoff dates if you still use this card. Paying for new charges comes out of your
              monthly total.
              {suggestion && suggestion.monthlyCharges > 0 && ' Filled in from your last 3 months.'}
            </p>
          </div>
        )}

        <label className={styles.check}>
          <input type="checkbox" checked={hasPromo} onChange={(e) => setHasPromo(e.target.checked)} />
          This has a promotional APR
        </label>
        {hasPromo && (
          <div className={styles.row}>
            <Input
              label="Promotional APR (%)" id="debt-promo-apr" inputMode="decimal" value={promoApr}
              onChange={(e) => setPromoApr(e.target.value)}
            />
            <Input
              label="Ends on" id="debt-promo-end" type="date" value={promoEnd}
              onChange={(e) => setPromoEnd(e.target.value)}
            />
          </div>
        )}

        {error && <p className={styles.error} role="alert">{error}</p>}

        <div className={styles.footer}>
          <Button variant="ghost" type="button" onClick={onClose}>Cancel</Button>
          <Button type="submit" disabled={saving} data-testid="debt-save">{saving ? 'Saving…' : 'Save'}</Button>
        </div>
      </form>
    </Modal>
  );
}

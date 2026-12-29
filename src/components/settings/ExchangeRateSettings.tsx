import { useState, useEffect, useId, useRef } from 'react';
import { createPortal } from 'react-dom';
import { ExchangeRate } from '../../types';
import { exchangeRatesApi } from '../../api/exchange_rates';
import { todayISO } from '../../utils/formatDate';
import { Button } from '../ui/Button';
import { ConfirmDialog } from '../ui/ConfirmDialog';
import { useConfirmDelete } from '../../hooks/useConfirmDelete';
import styles from './ExchangeRateSettings.module.css';

export function ExchangeRateSettings() {
  const [rates, setRates] = useState<ExchangeRate[]>([]);
  const [fromCurrency, setFromCurrency] = useState('USD');
  const [toCurrency, setToCurrency] = useState('EUR');
  const [rate, setRate] = useState('');
  const [date, setDate] = useState(todayISO());
  const [error, setError] = useState('');
  const id = useId();
  const fromRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const deletedIndex = useRef<number | null>(null);

  useEffect(() => {
    exchangeRatesApi.getAll().then(setRates).catch((err) => setError(String(err)));
  }, []);

  // The focused delete button went away with its row: move to the next, previous or first field.
  useEffect(() => {
    const index = deletedIndex.current;
    if (index === null) return;
    deletedIndex.current = null;
    const buttons = listRef.current?.querySelectorAll('button') ?? [];
    (buttons[Math.min(index, buttons.length - 1)] ?? fromRef.current)?.focus();
  }, [rates]);

  async function handleAdd() {
    const rateNum = parseFloat(rate);
    if (!fromCurrency || !toCurrency || isNaN(rateNum) || rateNum <= 0) {
      setError('Please fill in all fields with valid values.');
      return;
    }
    if (fromCurrency === toCurrency) {
      setError('Currencies must be different.');
      return;
    }

    setError('');
    try {
      const created = await exchangeRatesApi.create({
        fromCurrency: fromCurrency.toUpperCase(),
        toCurrency: toCurrency.toUpperCase(),
        rate: rateNum,
        date,
      });
      setRates((prev) => [created, ...prev]);
      setRate('');
    } catch (err) {
      setError(String(err));
    }
  }

  const deleteFlow = useConfirmDelete<ExchangeRate>({
    onConfirm: async (target) => {
      try {
        await exchangeRatesApi.delete(target.id);
        deletedIndex.current = rates.findIndex((r) => r.id === target.id);
        setRates((prev) => prev.filter((r) => r.id !== target.id));
      } catch (err) {
        setError(String(err));
      }
    },
  });

  return (
    <div className={styles.section}>
      <h3 className={styles.heading}>Exchange Rates</h3>
      <p className={styles.description}>
        Manually enter exchange rates for currency conversion.
      </p>

      {error && <div className={styles.error}>{error}</div>}

      <div className={styles.form}>
        <div className={styles.fieldGroup}>
          <label className={styles.label} htmlFor={`${id}-from`}>From</label>
          <input
            ref={fromRef}
            id={`${id}-from`}
            className={styles.input}
            value={fromCurrency}
            onChange={(e) => setFromCurrency(e.target.value)}
            maxLength={3}
            placeholder="USD"
          />
        </div>
        <div className={styles.fieldGroup}>
          <label className={styles.label} htmlFor={`${id}-to`}>To</label>
          <input
            id={`${id}-to`}
            className={styles.input}
            value={toCurrency}
            onChange={(e) => setToCurrency(e.target.value)}
            maxLength={3}
            placeholder="EUR"
          />
        </div>
        <div className={styles.fieldGroup}>
          <label className={styles.label} htmlFor={`${id}-rate`}>Rate</label>
          <input
            id={`${id}-rate`}
            className={styles.input}
            type="number"
            step="0.0001"
            value={rate}
            onChange={(e) => setRate(e.target.value)}
            placeholder="0.85"
          />
        </div>
        <div className={styles.fieldGroup}>
          <label className={styles.label} htmlFor={`${id}-date`}>Date</label>
          <input
            id={`${id}-date`}
            className={styles.input}
            type="date"
            value={date}
            onChange={(e) => setDate(e.target.value)}
          />
        </div>
        <Button variant="primary" size="sm" onClick={handleAdd}>
          Add Rate
        </Button>
      </div>

      {rates.length > 0 && (
        <div className={styles.rateList} ref={listRef}>
          {rates.map((r) => (
            <div key={r.id} className={styles.rateRow}>
              <span className={styles.pair}>
                {r.fromCurrency}/{r.toCurrency}
              </span>
              <span className={styles.rateValue}>{r.rate.toFixed(4)}</span>
              <span className={styles.rateDate}>{r.date}</span>
              <button
                className={styles.deleteBtn}
                onClick={() => deleteFlow.request(r)}
                title="Delete rate"
                aria-label={`Delete rate ${r.fromCurrency}/${r.toCurrency} on ${r.date}`}
              >
                x
              </button>
            </div>
          ))}
        </div>
      )}

      {/* Portal: keeps the dialog outside whatever contains this section. */}
      {deleteFlow.pending && createPortal(
        <ConfirmDialog
          title="Delete Rate"
          message={`Delete the ${deleteFlow.pending.fromCurrency}/${deleteFlow.pending.toCurrency} rate of ${deleteFlow.pending.date}? This cannot be undone.`}
          confirmLabel="Delete"
          onConfirm={deleteFlow.confirm}
          onCancel={deleteFlow.cancel}
        />,
        document.body,
      )}
    </div>
  );
}

import { useState, useEffect } from 'react';
import { createPortal } from 'react-dom';
import { Category, CreateSplitInput, TransactionSplit } from '../../types';
import { splitsApi } from '../../api/splits';
import { formatCurrency, parseCurrency } from '../../utils/formatCurrency';
import { ConfirmDialog } from '../ui/ConfirmDialog';
import { useConfirmDelete } from '../../hooks/useConfirmDelete';
import styles from './SplitEditor.module.css';

interface SplitEditorProps {
  transactionId: string;
  parentAmount: number;
  categories: Category[];
  onSaved: () => void;
}

interface SplitRow {
  categoryId: string;
  amount: string;
  description: string;
}

function toSplitRows(splits: TransactionSplit[]): SplitRow[] {
  return splits.map((s) => ({
    categoryId: s.categoryId,
    amount: (s.amount / 100).toFixed(2),
    description: s.description,
  }));
}

/** One row holding the whole amount: the starting point for a new split. */
function fullAmountRow(amount: number): SplitRow {
  return { categoryId: '', amount: (amount / 100).toFixed(2), description: '' };
}

export function SplitEditor({ transactionId, parentAmount, categories, onSaved }: SplitEditorProps) {
  const [rows, setRows] = useState<SplitRow[]>([]);
  const [existing, setExisting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    splitsApi.getAll(transactionId).then((splits) => {
      if (splits.length > 0) {
        setRows(toSplitRows(splits));
        setExisting(true);
      } else {
        setRows([fullAmountRow(parentAmount)]);
      }
    }).catch(() => {});
  }, [transactionId, parentAmount]);

  const expenseCategories = categories.filter((c) => c.type === 'expense' && !c.isArchived);

  function updateRow(index: number, field: keyof SplitRow, value: string) {
    setRows((prev) => prev.map((r, i) => i === index ? { ...r, [field]: value } : r));
  }

  function addRow() {
    setRows((prev) => [...prev, { categoryId: '', amount: '0.00', description: '' }]);
  }

  function removeRow(index: number) {
    if (rows.length <= 1) return;
    setRows((prev) => prev.filter((_, i) => i !== index));
  }

  const splitSum = rows.reduce((sum, r) => sum + (parseCurrency(r.amount) ?? 0), 0);
  const isValid = splitSum === parentAmount && rows.every((r) => r.categoryId !== '' && parseCurrency(r.amount) !== null);

  async function handleSave() {
    if (!isValid) return;
    setSaving(true);
    setError('');
    try {
      const inputs: CreateSplitInput[] = rows.map((r) => ({
        categoryId: r.categoryId,
        amount: parseCurrency(r.amount) ?? 0,
        description: r.description,
      }));
      if (existing) {
        await splitsApi.update(transactionId, inputs);
      } else {
        await splitsApi.create(transactionId, inputs);
      }
      onSaved();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  const removeFlow = useConfirmDelete<string>({
    onConfirm: async (id) => {
      try {
        await splitsApi.delete(id);
        setRows([fullAmountRow(parentAmount)]);
        setExisting(false);
        setError('');
        onSaved();
      } catch (err) {
        setError(String(err));
      }
    },
  });

  return (
    <div className={styles.editor}>
      <div className={styles.header}>
        <span>Split Transaction</span>
        {existing && (
          <button className={styles.removeBtn} onClick={() => removeFlow.request(transactionId)} type="button" title="Remove all splits">
            Remove Splits
          </button>
        )}
      </div>

      {rows.map((row, i) => (
        <div key={i} className={styles.splitRow} role="group" aria-label={`Split row ${i + 1}`}>
          <select
            className={styles.select}
            aria-label={`Category for split ${i + 1}`}
            value={row.categoryId}
            onChange={(e) => updateRow(i, 'categoryId', e.target.value)}
          >
            <option value="">Category...</option>
            {expenseCategories.map((c) => (
              <option key={c.id} value={c.id}>{c.name}</option>
            ))}
          </select>

          <input
            className={styles.amountInput}
            aria-label={`Amount for split ${i + 1}`}
            value={row.amount}
            onChange={(e) => updateRow(i, 'amount', e.target.value)}
            placeholder="0.00"
          />

          <input
            className={styles.descInput}
            aria-label={`Description for split ${i + 1}`}
            value={row.description}
            onChange={(e) => updateRow(i, 'description', e.target.value)}
            placeholder="Description..."
          />

          <button
            className={styles.removeBtn}
            onClick={() => removeRow(i)}
            type="button"
            disabled={rows.length <= 1}
            aria-label={`Remove split ${i + 1}`}
          >
            &times;
          </button>
        </div>
      ))}

      <div className={styles.footer}>
        <div>
          <button className={styles.addBtn} onClick={addRow} type="button">+ Add row</button>
          <span className={`${styles.total} ${isValid ? styles.valid : styles.invalid}`} aria-live="polite">
            {' '}{formatCurrency(splitSum)} / {formatCurrency(parentAmount)}
          </span>
        </div>
        <button
          className={styles.addBtn}
          onClick={handleSave}
          disabled={!isValid || saving}
          type="button"
          style={{ fontWeight: 600 }}
        >
          {saving ? 'Saving...' : existing ? 'Update Splits' : 'Save Splits'}
        </button>
      </div>

      {error && <p style={{ color: 'var(--color-expense)', fontSize: 12 }}>{error}</p>}

      {/* Portal: this editor sits inside a form, which the dialog buttons would submit. */}
      {removeFlow.pending && createPortal(
        <ConfirmDialog
          title="Remove Splits"
          message="Remove all splits from this transaction? This cannot be undone."
          confirmLabel="Remove"
          onConfirm={removeFlow.confirm}
          onCancel={removeFlow.cancel}
        />,
        document.body,
      )}
    </div>
  );
}

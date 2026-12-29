import { BudgetStatusCardData } from '../../../types';
import { formatCurrency } from '../../../utils/formatCurrency';
import styles from './Cards.module.css';

export function BudgetStatusCard({ data }: { data: BudgetStatusCardData }) {
  return (
    <div className={styles.card}>
      <div className={styles.cardLabel}>Budget Status — {data.periodLabel}</div>
      {data.items.length === 0 ? (
        <div className={styles.meta}>No budget data for this period</div>
      ) : (
        <div className={styles.budgetList}>
          {data.items.map((item, i) => {
            const limit = item.spent + item.available; // budgeted plus rollover
            const over = item.available < 0;
            const pct = limit > 0 ? (item.spent / limit) * 100 : over ? 100 : 0;
            return (
              <div key={i} className={styles.budgetItem}>
                <div className={styles.budgetHeader}>
                  <span style={{ color: item.color }}>{item.categoryName}</span>
                  <span className={over ? styles.overBudget : styles.meta}>
                    {formatCurrency(item.spent)} / {formatCurrency(limit)}
                  </span>
                </div>
                <div className={styles.progressTrack}>
                  <div
                    className={over ? styles.progressBarOver : styles.progressBar}
                    style={{ width: `${Math.min(pct, 100)}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

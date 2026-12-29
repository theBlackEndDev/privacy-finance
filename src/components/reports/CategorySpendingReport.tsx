import {
  BarChart, Bar, XAxis, YAxis, Tooltip, ResponsiveContainer, Cell,
} from 'recharts';
import { reportsApi } from '../../api/reports';
import { formatCurrency } from '../../utils/formatCurrency';
import { useReport } from './useReport';
import { TICK_STYLE, TOOLTIP_STYLE, dollarTickFormatter } from './chartConfig';
import styles from './CategorySpendingReport.module.css';

interface Props {
  startDate: string;
  endDate: string;
  onData?: (data: unknown) => void;
}

export function CategorySpendingReport({ startDate, endDate, onData }: Props) {
  const { data = [], status } = useReport(reportsApi.getCategorySpending, startDate, endDate, 'category spending', styles.empty, onData);

  if (status) return status;

  if (data.length === 0) {
    return <div className={styles.empty}>No spending data for selected period</div>;
  }

  const chartData = data.map((d) => ({
    name: d.categoryName,
    total: d.total,
    color: d.categoryColor,
    percentage: d.percentage,
  }));

  return (
    <div className={styles.wrapper} data-testid="report-category-spending">
      <ResponsiveContainer width="100%" height={Math.max(200, data.length * 40 + 40)}>
        <BarChart data={chartData} layout="vertical" barSize={20}>
          <XAxis
            type="number"
            tickFormatter={dollarTickFormatter}
            tick={TICK_STYLE}
            axisLine={false}
            tickLine={false}
          />
          <YAxis
            type="category"
            dataKey="name"
            tick={TICK_STYLE}
            axisLine={false}
            tickLine={false}
            width={120}
          />
          <Tooltip
            formatter={(value) => [formatCurrency(typeof value === 'number' ? value : 0), 'Spending']}
            {...TOOLTIP_STYLE}
          />
          <Bar dataKey="total" radius={[0, 4, 4, 0]}>
            {chartData.map((entry, i) => (
              <Cell key={i} fill={entry.color} />
            ))}
          </Bar>
        </BarChart>
      </ResponsiveContainer>

      <div className={styles.table}>
        {data.map((row) => (
          <div key={row.categoryId ?? 'uncategorized'} className={styles.row}>
            <span className={styles.dot} style={{ background: row.categoryColor }} />
            <span className={styles.catName}>{row.categoryName}</span>
            <span className={styles.pct}>{row.percentage.toFixed(1)}%</span>
            <span className={styles.amount}>{formatCurrency(row.total)}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

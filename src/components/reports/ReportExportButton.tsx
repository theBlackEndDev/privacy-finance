import { save } from '@tauri-apps/plugin-dialog';
import { Button } from '../ui/Button';
import { useToast } from '../ui/Toast';
import { exportApi } from '../../api/export';

interface Props {
  data: unknown;
  filename: string;
  format: 'csv' | 'json';
}

export function ReportExportButton({ data, filename, format }: Props) {
  const toast = useToast();

  // A blob download does nothing in the packaged app: WKWebView cancels it.
  async function handleExport() {
    const content = format === 'json' ? JSON.stringify(toDollars(data), null, 2) : convertToCsv(data);
    try {
      const path = await save({
        defaultPath: `${filename}.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (!path) return;
      await exportApi.writeReport(path, content);
      toast('Report exported');
    } catch (e) {
      toast(`Export failed: ${e}`, 'error');
    }
  }

  return (
    <Button size="sm" variant="ghost" onClick={handleExport}>
      Export {format.toUpperCase()}
    </Button>
  );
}

// Every money field in the report types is an integer number of cents.
const CENT_KEYS = new Set(['income', 'expense', 'net', 'cumulative', 'total', 'balance']);

function toDollars(data: unknown): unknown {
  if (Array.isArray(data)) return data.map(toDollars);
  if (data === null || typeof data !== 'object') return data;
  return Object.fromEntries(Object.entries(data).map(([key, value]) => [
    key,
    CENT_KEYS.has(key) && typeof value === 'number' ? value / 100 : toDollars(value),
  ]));
}

type AccountValue = { accountName: string; balance: number };

/** One column per account in place of the Net Worth report's nested `accounts` list. */
function flattenRow(row: Record<string, unknown>): Map<string, unknown> {
  const cells = new Map<string, unknown>();
  for (const [key, value] of Object.entries(row)) {
    if (key !== 'accounts' || !Array.isArray(value)) {
      cells.set(key, value);
      continue;
    }
    for (const account of value as AccountValue[]) {
      // Do not let an account overwrite a column with the same name.
      let name = account.accountName;
      for (let n = 2; cells.has(name) || name in row; n++) name = `${account.accountName} (${n})`;
      cells.set(name, account.balance);
    }
  }
  return cells;
}

function csvCell(value: unknown, isAmount = false): string {
  let str = String(value ?? '');
  if (isAmount && typeof value === 'number') str = value.toFixed(2);
  // A leading = + - @ makes a spreadsheet run the text as a formula.
  else if (typeof value === 'string' && /^[=+\-@]/.test(str)) str = `'${str}`;
  return /[",\r\n]/.test(str) ? `"${str.replace(/"/g, '""')}"` : str;
}

export function convertToCsv(data: unknown): string {
  if (!Array.isArray(data) || data.length === 0) return '';
  const source = data as Record<string, unknown>[];
  const rows = (toDollars(source) as Record<string, unknown>[]).map(flattenRow);
  const headers = [...new Set(rows.flatMap((row) => [...row.keys()]))];
  // Account columns are amounts too, whatever the account is called.
  const plainKeys = new Set(Object.keys(source[0]).filter((key) => !CENT_KEYS.has(key)));
  const lines = rows.map((row) =>
    headers.map((h) => csvCell(row.get(h), !plainKeys.has(h))).join(',')
  );
  return [headers.map((h) => csvCell(h)).join(','), ...lines].join('\n');
}

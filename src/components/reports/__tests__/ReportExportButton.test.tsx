import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ReportExportButton } from '../ReportExportButton';
import { ToastProvider } from '../../ui/Toast';

const save = vi.hoisted(() => vi.fn());
const writeReport = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/plugin-dialog', () => ({ save }));
vi.mock('../../../api/export', () => ({ exportApi: { writeReport } }));

async function exportReport(format: 'csv' | 'json') {
  render(
    <ToastProvider>
      <ReportExportButton data={[{ payee: 'Shop', total: 1200 }]} filename="report-payees" format={format} />
    </ToastProvider>,
  );
  await userEvent.click(screen.getByRole('button', { name: `Export ${format.toUpperCase()}` }));
}

describe('ReportExportButton', () => {
  beforeEach(() => {
    save.mockReset().mockResolvedValue('/tmp/out');
    writeReport.mockReset().mockResolvedValue(undefined);
  });

  it.each([
    ['csv', 'payee,total\nShop,12.00'],
    ['json', JSON.stringify([{ payee: 'Shop', total: 12 }], null, 2)],
  ] as const)('writes %s to the chosen path and confirms', async (format, contents) => {
    await exportReport(format);

    expect(save).toHaveBeenCalledWith({
      defaultPath: `report-payees.${format}`,
      filters: [{ name: format.toUpperCase(), extensions: [format] }],
    });
    expect(writeReport).toHaveBeenCalledWith('/tmp/out', contents);
    expect(await screen.findByRole('status')).toHaveTextContent('Report exported');
  });

  it('says nothing when the dialog is cancelled', async () => {
    save.mockResolvedValue(null);
    await exportReport('csv');

    expect(writeReport).not.toHaveBeenCalled();
    expect(screen.queryByTestId('toast')).not.toBeInTheDocument();
  });

  it('shows the error when the write fails', async () => {
    writeReport.mockRejectedValue('permission denied');
    await exportReport('csv');

    expect(await screen.findByRole('alert')).toHaveTextContent('Export failed: permission denied');
  });
});

import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { SettingsModal } from '../SettingsModal';

const getBackupInfo = vi.fn();
const restoreBackup = vi.fn();
const toast = vi.fn();

vi.mock('@tauri-apps/plugin-dialog', () => ({
  save: vi.fn(),
  open: () => Promise.resolve('/tmp/backup.db'),
}));
vi.mock('../../../api/backup', () => ({
  backupApi: {
    createBackup: vi.fn(),
    getBackupInfo: (...args: unknown[]) => getBackupInfo(...args),
    restoreBackup: (...args: unknown[]) => restoreBackup(...args),
  },
}));
vi.mock('../../../api/settings', () => ({
  settingsApi: { get: () => Promise.resolve(null), set: vi.fn(), deleteAllData: vi.fn() },
}));
vi.mock('../../ui/Toast', () => ({ useToast: () => toast }));
vi.mock('../../../context/AppContext', () => ({ useApp: () => ({ theme: 'dark', setTheme: vi.fn() }) }));
vi.mock('../../settings/ExchangeRateSettings', () => ({ ExchangeRateSettings: () => null }));
vi.mock('../../encryption/EncryptionSettings', () => ({ EncryptionSettings: () => null }));
vi.mock('../../settings/AISearchSettings', () => ({ AISearchSettings: () => null }));

const info = {
  fileSizeBytes: 1024, accountCount: 1, categoryCount: 2, transactionCount: 3,
  recurringCount: 0, dateRangeFrom: null, dateRangeTo: null,
};

describe('SettingsModal restore', () => {
  it('asks for the password of an encrypted backup and warns before replacing data', async () => {
    getBackupInfo.mockImplementation((_path: string, password?: string) => {
      if (!password) {
        return Promise.reject('Validation error: This backup is encrypted. Enter the password it was made with.');
      }
      return password === 'right'
        ? Promise.resolve(info)
        : Promise.reject('Validation error: Incorrect password, or this file is not a PrivacyFinance backup');
    });
    restoreBackup.mockReturnValue(new Promise(() => {}));
    render(<SettingsModal onClose={() => {}} />);

    fireEvent.click(screen.getByText('Restore from Backup'));
    const field = await screen.findByLabelText(/This backup is encrypted/);

    fireEvent.change(field, { target: { value: 'wrong' } });
    fireEvent.click(screen.getByText('Continue'));
    await waitFor(() => expect(toast).toHaveBeenCalledWith(expect.stringContaining('Incorrect password'), 'error'));
    expect(screen.queryByText('Confirm Restore')).not.toBeInTheDocument();

    await waitFor(() => expect(screen.getByText('Continue')).toBeEnabled());
    fireEvent.change(field, { target: { value: 'right' } });
    fireEvent.click(screen.getByText('Continue'));
    const confirm = await screen.findByText('Confirm Restore');
    expect(screen.getByText(/Your current data will be replaced/)).toBeInTheDocument();
    expect(confirm.className).toContain('danger');

    fireEvent.click(confirm);
    expect(restoreBackup).toHaveBeenCalledWith('/tmp/backup.db', 'right');
  });
});

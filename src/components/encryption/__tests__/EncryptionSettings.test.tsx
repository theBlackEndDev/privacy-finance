import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { EncryptionSettings } from '../EncryptionSettings';

const changePassword = vi.fn();

vi.mock('../../../api/encryption', () => ({
  encryptionApi: {
    checkStatus: () => Promise.resolve({ isEncrypted: true }),
    changePassword: (...args: unknown[]) => changePassword(...args),
  },
}));
vi.mock('../../ui/Toast', () => ({ useToast: () => vi.fn() }));

describe('EncryptionSettings change password', () => {
  it('requires the new password to be typed twice the same', async () => {
    changePassword.mockResolvedValue(undefined);
    render(<EncryptionSettings />);
    fireEvent.click(await screen.findByText('Change Password'));

    const type = (label: string, value: string) =>
      fireEvent.change(screen.getByLabelText(label), { target: { value } });
    type('Current password', 'old');
    type('New password', 'fresh');
    type('Confirm new password', 'frseh');
    const submit = screen.getByRole('button', { name: 'Change Password' });
    expect(submit).toBeDisabled();

    type('Confirm new password', 'fresh');
    fireEvent.click(submit);
    expect(changePassword).toHaveBeenCalledWith('old', 'fresh');
    await screen.findByText('Disable');
  });
});

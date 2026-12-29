import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { RulesPage } from '../RulesPage';
import { ToastProvider } from '../../components/ui/Toast';

const rule = vi.hoisted(() => ({ id: 'r1', name: 'Netflix', matchField: 'payee', matchType: 'contains', pattern: 'N', isActive: true, applyCount: 0 }));

vi.mock('../../api/rules', () => ({
  rulesApi: {
    getAll: () => Promise.resolve([{ ...rule }]),
    update: () => { rule.isActive = !rule.isActive; return Promise.resolve(); },
  },
}));
vi.mock('../../context/CategoryContext', () => ({ useCategories: () => ({ categories: [] }) }));

describe('RulesPage', () => {
  it('keeps keyboard focus on the toggle while the list reloads', async () => {
    render(<ToastProvider><RulesPage /></ToastProvider>);
    const toggle = await screen.findByRole('button', { name: 'Active, deactivate rule Netflix' });
    toggle.focus();
    await userEvent.keyboard('{Enter}');

    expect(await screen.findByRole('button', { name: 'Inactive, activate rule Netflix' })).toBe(toggle);
    expect(toggle).toHaveFocus();
  });
});

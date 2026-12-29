import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { RulesList } from '../RulesList';
import type { CategorizationRule } from '../../../types';

const rule = {
  id: 'r1', name: 'Netflix', matchField: 'payee', matchType: 'contains', pattern: 'NETFLIX',
  isActive: true, applyCount: 0,
} as CategorizationRule;

describe('RulesList keyboard', () => {
  it.each(['{Enter}', ' '])('toggles the rule status with %j', async (key) => {
    const onToggleActive = vi.fn();
    render(<RulesList rules={[rule]} onToggleActive={onToggleActive}
      onEdit={() => {}} onDelete={() => {}} onMove={() => {}} onTest={() => {}} />);
    screen.getByRole('button', { name: 'Active, deactivate rule Netflix' }).focus();
    await userEvent.keyboard(key);
    expect(onToggleActive).toHaveBeenCalledExactlyOnceWith(rule);
  });
});

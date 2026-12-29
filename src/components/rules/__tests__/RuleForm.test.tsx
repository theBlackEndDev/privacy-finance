import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { RuleForm } from '../RuleForm';
import { RulesList } from '../RulesList';
import type { CategorizationRule, Category } from '../../../types';

const categories = [{ id: 'c1', name: 'Food', isArchived: false }] as Category[];
const rule = (pattern: string, matchType = 'exact') => ({
  id: 'r1', name: 'Twelve', matchField: 'amount', matchType, pattern,
  categoryId: 'c1', priority: 0, isActive: true, applyCount: 0,
}) as CategorizationRule;

const none = () => {};
const patternInput = () => screen.getByTestId('rule-pattern-input');

function renderForm(initial?: CategorizationRule) {
  const onSubmit = vi.fn();
  render(<RuleForm initial={initial} categories={categories} onSubmit={onSubmit} onCancel={none} />);
  return onSubmit;
}

describe('amount rules in RuleForm', () => {
  it('rejects a pattern that is not a number', async () => {
    const onSubmit = renderForm();
    await userEvent.type(screen.getByLabelText('Rule Name'), 'Twelve');
    await userEvent.selectOptions(screen.getByLabelText('Match Field'), 'amount');
    await userEvent.selectOptions(screen.getByLabelText('Assign Category'), 'c1');
    await userEvent.type(patternInput(), '12,50');
    await userEvent.click(screen.getByTestId('rule-submit-btn'));

    expect(screen.getByRole('alert')).toHaveTextContent('Enter an amount as a number, like 12, 12.00 or 1,200.50.');
    expect(onSubmit).not.toHaveBeenCalled();

    await userEvent.clear(patternInput());
    await userEvent.type(patternInput(), '$1,200.50');
    await userEvent.click(screen.getByTestId('rule-submit-btn'));
    expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({ pattern: '$1,200.50' }));
  });

  it('says an older rule is in cents and submits it unchanged', async () => {
    const onSubmit = renderForm(rule('1200'));
    expect(screen.getByTestId('rule-pattern-cents-note')).toHaveTextContent('1200 means $12.00');
    await userEvent.click(screen.getByTestId('rule-submit-btn'));
    expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({ pattern: '1200' }));

    await userEvent.clear(patternInput());
    await userEvent.type(patternInput(), '12.00');
    expect(screen.queryByTestId('rule-pattern-cents-note')).not.toBeInTheDocument();
  });

  it('shows a dollar pattern without its stored marker', () => {
    renderForm(rule('$12.00'));
    expect(patternInput()).toHaveValue('12.00');
    expect(screen.queryByTestId('rule-pattern-cents-note')).not.toBeInTheDocument();
  });
});

describe('amount rules in RulesList', () => {
  const list = (r: CategorizationRule) => render(
    <RulesList rules={[r]} onEdit={none} onDelete={none} onToggleActive={none} onMove={none} onTest={none} />,
  );

  it.each([
    ['1200', 'exact', 'Older rule in cents: matches $12.00'],
    ['99', 'contains', 'Older rule: compared in cents'],
    ['^12', 'regex', 'Older rule: compared in cents'],
  ])('labels the older rule %s (%s)', (pattern, matchType, note) => {
    list(rule(pattern, matchType));
    expect(screen.getByTestId('rule-cents-note')).toHaveTextContent(note);
  });

  it.each([['$12', 'exact'], ['$^12', 'regex'], ['12.00', 'exact']])('does not label %s (%s)', (pattern, matchType) => {
    list(rule(pattern, matchType));
    expect(screen.queryByTestId('rule-cents-note')).not.toBeInTheDocument();
    expect(screen.getByText(pattern.replace(/^\$/, ''))).toBeInTheDocument();
  });
});

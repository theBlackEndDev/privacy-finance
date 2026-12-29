import { describe, it, expect, vi, afterEach } from 'vitest';
import { useState } from 'react';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MonthPicker } from '../MonthPicker';

const onChange = vi.fn();

function Harness() {
  const [value, setValue] = useState('2026-12');
  return (
    <>
      <MonthPicker value={value} onChange={(v) => { onChange(v); setValue(v); }} testId="dashboard-month" />
      <button>Outside</button>
    </>
  );
}

const trigger = () => screen.getByTestId('dashboard-month');
const month = (name: string) => screen.getByRole('button', { name });

async function open() {
  const user = userEvent.setup();
  render(<Harness />);
  await user.click(trigger());
  return user;
}

describe('MonthPicker', () => {
  afterEach(() => {
    onChange.mockReset();
    vi.useRealTimers();
  });

  it('opens a dialog with the chosen month marked and focused, and no text input', async () => {
    render(<Harness />);
    expect(trigger()).toHaveTextContent('December 2026');
    expect(trigger()).toHaveAttribute('aria-haspopup', 'dialog');
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    await userEvent.click(trigger());

    expect(trigger()).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('dialog', { name: 'Choose month' })).toBeInTheDocument();
    expect(month('December')).toHaveAttribute('aria-pressed', 'true');
    expect(month('December')).toHaveFocus();
    expect(month('January')).toHaveAttribute('aria-pressed', 'false');
    expect(document.querySelector('input')).toBeNull();
  });

  it('chooses a month, closes and returns focus', async () => {
    const user = await open();
    await user.click(month('March'));

    expect(onChange).toHaveBeenCalledWith('2026-03');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(trigger()).toHaveTextContent('March 2026');
    expect(trigger()).toHaveFocus();
  });

  it('changes year before choosing', async () => {
    const user = await open();
    await user.click(screen.getByRole('button', { name: 'Previous year' }));
    expect(screen.getByRole('group', { name: 'Months of 2025' })).toBeInTheDocument();
    expect(month('December')).toHaveAttribute('aria-pressed', 'false');
    await user.click(screen.getByRole('button', { name: 'Next year' }));
    await user.click(screen.getByRole('button', { name: 'Next year' }));
    await user.click(month('February'));

    expect(onChange).toHaveBeenCalledWith('2027-02');
  });

  it('marks the current month and jumps to it with This month', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 4, 15));
    const user = await open();
    expect(month('May')).toHaveAttribute('aria-current', 'date');
    expect(month('December')).not.toHaveAttribute('aria-current');

    await user.click(screen.getByRole('button', { name: 'This month' }));
    expect(onChange).toHaveBeenCalledWith('2026-05');
    expect(trigger()).toHaveFocus();
  });

  it('moves in the grid with arrow keys and chooses with Enter', async () => {
    const user = await open();
    await user.keyboard('{ArrowLeft}');
    expect(month('November')).toHaveFocus();
    await user.keyboard('{ArrowUp}');
    expect(month('July')).toHaveFocus();
    await user.keyboard('{ArrowDown}{ArrowRight}');
    expect(month('December')).toHaveFocus();
    await user.keyboard('{ArrowRight}{ArrowDown}');
    expect(month('December')).toHaveFocus();
    await user.keyboard('{ArrowUp}{Enter}');

    expect(onChange).toHaveBeenCalledWith('2026-08');
    expect(trigger()).toHaveFocus();
  });

  it('closes on Escape and returns focus to the button', async () => {
    const user = await open();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(trigger()).toHaveFocus();
    expect(onChange).not.toHaveBeenCalled();
  });

  it('tabs through the popover and closes when focus leaves it', async () => {
    const user = await open();
    await user.tab();
    expect(screen.getByRole('button', { name: 'This month' })).toHaveFocus();
    await user.tab({ shift: true });
    expect(month('December')).toHaveFocus();
    await user.tab();
    await user.tab();
    expect(screen.getByRole('button', { name: 'Outside' })).toHaveFocus();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('closes on a click outside', async () => {
    const user = await open();
    await user.click(screen.getByRole('button', { name: 'Outside' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });
});

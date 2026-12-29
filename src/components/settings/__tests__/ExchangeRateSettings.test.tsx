import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ExchangeRateSettings } from '../ExchangeRateSettings';

vi.mock('../../../api/exchange_rates', () => ({
  exchangeRatesApi: {
    getAll: () => Promise.resolve(['01', '02', '03'].map((day) => (
      { id: day, fromCurrency: 'USD', toCurrency: 'EUR', rate: 0.9, date: `2026-01-${day}` }
    ))),
    delete: () => Promise.resolve(),
  },
}));

const name = (day: string) => `Delete rate USD/EUR on 2026-01-${day}`;

async function remove(day: string) {
  await userEvent.click(screen.getByRole('button', { name: name(day) }));
  await userEvent.click(screen.getByTestId('confirm-yes'));
}

describe('ExchangeRateSettings', () => {
  it('moves focus to a neighbour when the focused rate is deleted', async () => {
    render(<ExchangeRateSettings />);
    await screen.findByRole('button', { name: name('02') });

    await remove('02');
    expect(screen.getByRole('button', { name: name('03') })).toHaveFocus();
    await remove('03');
    expect(screen.getByRole('button', { name: name('01') })).toHaveFocus();
    await remove('01');
    expect(screen.getByLabelText('From')).toHaveFocus();
  });
});

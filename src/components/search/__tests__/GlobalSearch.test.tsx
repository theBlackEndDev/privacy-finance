import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { GlobalSearch } from '../GlobalSearch';

const searchFull = vi.hoisted(() => vi.fn());
vi.mock('../../../api/search', () => ({ searchApi: { searchFull } }));
vi.mock('../../../context/AppContext', () => ({
  useApp: () => ({ navigate: () => {}, setPendingEditTransactionId: () => {} }),
}));

describe('GlobalSearch word search', () => {
  beforeEach(() => { searchFull.mockReset(); });

  it('says when nothing matches', async () => {
    searchFull.mockResolvedValue([]);
    render(<GlobalSearch />);
    await userEvent.type(screen.getByTestId('search-input'), 'zebra');

    expect(await screen.findByTestId('search-no-results')).toHaveTextContent('No results found');
    expect(screen.queryByRole('option')).not.toBeInTheDocument();

    await userEvent.clear(screen.getByTestId('search-input'));
    await vi.waitFor(() => expect(screen.queryByTestId('search-results')).not.toBeInTheDocument());
  });

  it('does not say it when there are matches', async () => {
    searchFull.mockResolvedValue([{ id: 't1', payee: 'Shop', snippet: 'Shop', amount: 100, kind: 'expense', date: '2026-01-01' }]);
    render(<GlobalSearch />);
    await userEvent.type(screen.getByTestId('search-input'), 'shop');

    expect(await screen.findByRole('option')).toBeInTheDocument();
    expect(screen.queryByText('No results found')).not.toBeInTheDocument();
  });
});

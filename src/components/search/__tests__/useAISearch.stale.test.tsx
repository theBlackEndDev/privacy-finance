import { describe, it, expect, vi } from 'vitest';
import { renderHook, act } from '@testing-library/react';
import { useAISearch } from '../../../hooks/useAISearch';

const mockSearch = vi.fn();

vi.mock('../../../api/ai_search', () => ({
  aiSearchApi: { search: (...args: unknown[]) => mockSearch(...args) },
}));

function deferred() {
  let resolve!: (value: unknown) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

describe('useAISearch stale responses', () => {
  it('ignores an answer or error that arrives after a newer question', async () => {
    const first = deferred();
    const second = deferred();
    const third = deferred();
    mockSearch
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(third.promise);
    const { result } = renderHook(() => useAISearch());

    act(() => { void result.current.search('first'); });
    act(() => { void result.current.search('second'); });
    await act(async () => { first.resolve({ textAnswer: 'old' }); });
    expect(result.current.result).toBeNull();
    expect(result.current.loading).toBe(true);

    await act(async () => { second.resolve({ textAnswer: 'new' }); });
    expect(result.current.result?.textAnswer).toBe('new');
    expect(result.current.loading).toBe(false);

    act(() => { void result.current.search('third'); });
    act(() => { result.current.clear(); });
    await act(async () => { third.reject(new Error('late')); });
    expect(result.current.result).toBeNull();
    expect(result.current.error).toBeNull();
    expect(result.current.loading).toBe(false);
  });
});

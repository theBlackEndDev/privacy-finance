import { describe, it, expect, vi } from 'vitest';
import { recurringApi } from '../recurring';

const mockInvoke = vi.fn();
vi.mock('../invoke', () => ({ invoke: (...args: unknown[]) => mockInvoke(...args) }));

describe('recurringApi.autoPost', () => {
  it('calls the auto_post_recurring command', () => {
    recurringApi.autoPost();
    expect(mockInvoke.mock.calls[0][0]).toBe('auto_post_recurring');
  });
});

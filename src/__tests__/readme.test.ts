import { describe, it, expect } from 'vitest';
import readme from '../../README.md?raw';
import ci from '../../.github/workflows/desktop-builds.yml?raw';

describe('README', () => {
  it('installs the Node version CI builds with on Linux', () => {
    const version = ci.match(/node-version: (\d+)/)?.[1];
    expect(version).toBeDefined();
    expect(readme).toContain(`deb.nodesource.com/setup_${version}.x`);
  });
});

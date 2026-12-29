// The e2e suite deletes its database, so it must never share one with the real app.
// Read as text: nothing here may run the e2e helpers.
import { describe, it, expect } from 'vitest';
import appConfig from '../../src-tauri/tauri.conf.json';
import e2eConfig from '../../src-tauri/tauri.e2e.conf.json';
import pkg from '../../package.json';
import helpers from '../../e2e/helpers/app.ts?raw';
import wdio from '../../e2e/wdio.conf.ts?raw';

describe('e2e isolation', () => {
  it('builds the app under its own identifier, into its own target directory', () => {
    expect(e2eConfig.identifier).toBe(`${appConfig.identifier}.e2e`);
    const build = pkg.scripts['test:e2e:build'];
    expect(build).toContain('--config src-tauri/tauri.e2e.conf.json');
    expect(build).toContain('CARGO_TARGET_DIR="$PWD/src-tauri/target/e2e"');
    expect(wdio).toContain("'src-tauri/target/e2e/debug/privacy-finance'");
  });

  it('only resets the database of that identifier', () => {
    expect(helpers).toContain(`const E2E_IDENTIFIER = '${e2eConfig.identifier}';`);
    expect(helpers).not.toContain(`/${appConfig.identifier}'`);
    expect(helpers).toContain('if (!dir.endsWith(E2E_IDENTIFIER))');
  });
});

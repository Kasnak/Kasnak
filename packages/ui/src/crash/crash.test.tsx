// MA-15: crash screen, crash notice, Report a problem.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import type { CrashApi, CrashStatus } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { AppContext } from '../app/context';
import { shownBuild } from '../app/buildInfo';
import { createI18n } from '../i18n';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { createMockEngine, type MockEngine } from '../testing/mockEngine';
import { CrashBoundary } from './CrashBoundary';
import { CUT_NOTE, ISSUE_URL, LOCAL_KEY, issueUrl, localCrashes, reportText, reportTitle } from './report';

afterEach(cleanup);

const LOG = { name: 'crash-2026-12-13T101530Z-0000000000.log', path: '/data/crashes/crash-2026-12-13T101530Z-0000000000.log', text: 'Kasnak crash log\nKind: panic\npanicked at src/x.rs:1:2:\nboom' };

function fakeCrashes(status: Partial<CrashStatus> = {}): CrashApi & { written: string[] } {
  const written: string[] = [];
  return {
    written,
    write: async (text) => void written.push(text),
    status: async () => ({ os: 'Windows 11 10.0.26100 (x86_64)', folder: '/data/crashes', latest: LOG, uncleanExit: false, ...status }),
  };
}

async function renderApp(crashes: CrashApi): Promise<MockEngine> {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' } });
  engine.host.crashes = crashes;
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

function Boom(): never {
  throw new Error('boom in render');
}

describe('crash screen', () => {
  it('replaces a failed UI with a calm message, logs the error and offers Reload and Report', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    try {
      for (const platform of ['desktop', 'web'] as const) {
        const engine = createMockEngine({ platform });
        const crashes = fakeCrashes();
        engine.host.crashes = crashes;
        const store = createAppStore();
        const i18n = createI18n('en');
        const controller = new Controller(engine, store, i18n);
        render(
          <I18nextProvider i18n={i18n}>
            <AppContext.Provider value={{ store, controller, engine }}>
              <CrashBoundary controller={controller}>
                <Boom />
              </CrashBoundary>
            </AppContext.Provider>
          </I18nextProvider>,
        );
        const alert = await screen.findByRole('alert', { name: 'Kasnak ran into a problem' });
        // what the reload keeps is said only where it is true
        expect(within(alert).queryByText(/come back when you reload/) !== null).toBe(platform === 'desktop');
        expect(within(alert).queryByText(/offers to restore them/) !== null).toBe(platform === 'web');
        expect(within(alert).getByRole('button', { name: 'Reload' })).toBeTruthy();
        await waitFor(() => expect(crashes.written).toHaveLength(1));
        expect(crashes.written[0]).toMatch(/^UI crash: Error: boom in render\n/);
        expect(crashes.written[0]).toMatch(/Components:[\s\S]*Boom/);
        fireEvent.click(within(alert).getByRole('button', { name: 'Report a problem' }));
        expect(await within(alert).findByLabelText('What happened?')).toBeTruthy();
        cleanup();
      }
    } finally {
      quiet.mockRestore();
    }
  });
});

describe('crash notice', () => {
  it('appears after a crash, opens the report and shows the logs', async () => {
    const engine = await renderApp(fakeCrashes({ uncleanExit: true }));
    const notice = (await screen.findByText('Kasnak closed unexpectedly last time.')).closest('.k-toast') as HTMLElement;
    fireEvent.click(within(notice).getByRole('button', { name: 'Show logs' }));
    expect(engine.mock.revealed).toEqual([LOG.path]);
    // an action closes the notice; it is not on a timer
    expect(screen.queryByText('Kasnak closed unexpectedly last time.')).toBeNull();
  });

  it('Report a problem from the notice opens the panel beside the canvas', async () => {
    await renderApp(fakeCrashes({ uncleanExit: true }));
    const notice = (await screen.findByText('Kasnak closed unexpectedly last time.')).closest('.k-toast') as HTMLElement;
    fireEvent.click(within(notice).getByRole('button', { name: 'Report a problem' }));
    const panel = await screen.findByRole('complementary', { name: 'Report a problem' });
    expect(await within(panel).findByText(LOG.name)).toBeTruthy();
  });

  it('stays away after a clean exit', async () => {
    const crashes = fakeCrashes({ uncleanExit: false });
    const status = vi.spyOn(crashes, 'status');
    await renderApp(crashes);
    await waitFor(() => expect(status).toHaveBeenCalled());
    expect(screen.queryByText('Kasnak closed unexpectedly last time.')).toBeNull();
  });
});

describe('Report a problem', () => {
  it('copies the report with the log only while it is ticked, and opens the issue page', async () => {
    const copied: string[] = [];
    const clip = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (s: string) => void copied.push(s) } });
    try {
      const engine = await renderApp(fakeCrashes());
      fireEvent.keyDown(within(screen.getByRole('navigation', { name: 'Main menu' })).getByRole('button', { name: 'Help' }), { key: 'Enter' });
      fireEvent.click(await screen.findByRole('menuitem', { name: /Report a problem/ }));
      const panel = await screen.findByRole('complementary', { name: 'Report a problem' });
      expect(await within(panel).findByText(/Windows 11 10\.0\.26100/)).toBeTruthy();
      fireEvent.change(within(panel).getByLabelText('What happened?'), { target: { value: 'Saving froze' } });
      fireEvent.click(within(panel).getByRole('button', { name: 'Copy report' }));
      await waitFor(() => expect(copied).toHaveLength(1));
      expect(copied[0]).toMatch(/^What happened:\nSaving froze\n/);
      expect(copied[0]).toContain('System: Windows 11 10.0.26100 (x86_64)');
      expect(copied[0]).toContain('panicked at src/x.rs:1:2:');
      fireEvent.click(within(panel).getByRole('checkbox', { name: 'Include the last crash log' }));
      fireEvent.click(within(panel).getByRole('button', { name: 'Copy report' }));
      await waitFor(() => expect(copied).toHaveLength(2));
      expect(copied[1]).not.toContain('panicked at');
      fireEvent.click(within(panel).getByRole('button', { name: 'Open issue page' }));
      await waitFor(() => expect(engine.mock.urls).toHaveLength(1));
      const url = new URL(engine.mock.urls[0]);
      expect(`${url.origin}${url.pathname}`).toBe(ISSUE_URL);
      expect(url.searchParams.get('title')).toMatch(/^Saving froze \(Kasnak /);
      expect(url.searchParams.get('body')).toBe(copied[1]);
      fireEvent.click(within(panel).getByRole('button', { name: 'Show logs folder' }));
      expect(engine.mock.revealed).toEqual([LOG.path]);
    } finally {
      if (clip) Object.defineProperty(navigator, 'clipboard', clip);
      else delete (navigator as { clipboard?: unknown }).clipboard;
    }
  });

  it('report text: the log only when given', () => {
    const build = shownBuild({ buildInfo: { version: '0.6.0', commit: 'abc1234', built: '2026-12-13T10:00:00Z' } });
    const base = { what: '  ', build, platform: 'desktop', language: 'en', os: 'TestOS' };
    const without = reportText({ ...base, log: null });
    expect(without).toMatch(/^What happened:\n\(not described\)\n\nKasnak 0\.6\.0 \(desktop\)\nCommit: abc1234\n/);
    expect(without).toContain('System: TestOS');
    expect(without).not.toContain('Crash log');
    const withLog = reportText({ ...base, log: LOG });
    expect(withLog).toContain(`Crash log (${LOG.name}):\n\`\`\`\n${LOG.text}\n\`\`\``);
    expect(reportTitle('', '0.6.0')).toBe('Problem report (Kasnak 0.6.0)');
    expect(reportTitle(`${'x'.repeat(100)}\nmore`, '0.6.0')).toBe(`${'x'.repeat(79)}… (Kasnak 0.6.0)`);
  });

  it('issue link: encoded, and cut to a safe length without splitting a character', () => {
    const short = issueUrl('A & B', 'line 1\nğ 😀 #?');
    expect(short.startsWith(`${ISSUE_URL}?title=`)).toBe(true);
    const u = new URL(short);
    expect(u.searchParams.get('title')).toBe('A & B');
    expect(u.searchParams.get('body')).toBe('line 1\nğ 😀 #?');
    const long = issueUrl('Crash', '😀'.repeat(5000), 2000);
    expect(long.length).toBeLessThanOrEqual(2000);
    const body = new URL(long).searchParams.get('body')!;
    expect(body.endsWith(`\n\n${CUT_NOTE}`)).toBe(true);
    expect(body.length).toBeGreaterThan(200);
    expect(Array.from(body.slice(0, -CUT_NOTE.length - 2)).every((ch) => ch === '😀')).toBe(true);
  });

  it('web: the last 10 errors in localStorage', async () => {
    localStorage.removeItem(LOCAL_KEY);
    const store = localCrashes();
    for (let i = 0; i < 12; i++) await store.write(`error ${i}`);
    const kept = JSON.parse(localStorage.getItem(LOCAL_KEY)!) as { text: string }[];
    expect(kept).toHaveLength(10);
    expect(kept[0].text).toMatch(/error 2$/);
    const status = await store.status();
    expect(status.latest?.text).toMatch(/error 11$/);
    expect(status.uncleanExit).toBe(false);
    localStorage.setItem(LOCAL_KEY, 'not json');
    expect((await store.status()).latest).toBeNull();
    localStorage.removeItem(LOCAL_KEY);
  });
});

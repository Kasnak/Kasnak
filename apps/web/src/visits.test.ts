import { describe, expect, it } from 'vitest';
import { visitUrl } from './visits';

describe('visitor statistics (D-111)', () => {
  it('sends only that the page was opened and where from', () => {
    const url = new URL(visitUrl('app.kasnak.org', 'https://kasnak.org/?a=1&b=2')!);
    expect(url.origin + url.pathname).toBe('https://kasnak-app.goatcounter.com/count');
    expect(Object.fromEntries(url.searchParams)).toEqual({ p: '/', t: 'Kasnak Web', r: 'https://kasnak.org/?a=1&b=2' });
  });

  it('counts nothing outside app.kasnak.org', () => {
    for (const host of ['localhost', '127.0.0.1', 'kasnak.org', 'example.org']) expect(visitUrl(host, '')).toBeNull();
  });
});

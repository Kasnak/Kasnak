// The start card on an empty design can be closed (owner request 2026-12-13).

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';

afterEach(cleanup);

describe('start card', () => {
  it('shows on an empty design and closes with its close button', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    render(<KasnakApp engine={engine} />);
    const title = await screen.findByRole('heading', { name: 'Let’s make something' });
    const card = title.closest('.k-empty') as HTMLElement;
    fireEvent.click(card.querySelector('.k-empty-close') as HTMLElement);
    await waitFor(() => expect(screen.queryByRole('heading', { name: 'Let’s make something' })).toBeNull());
  });
});

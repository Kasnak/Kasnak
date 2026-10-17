// Product preview (D-37): math helpers and the dialog.

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { getGarment } from '@kasnak/garments';
import type { Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';
import { applyMatrix, calibrate, compose, fitBounds, photoMatrix, productName } from './lib/preview';
import { bestPlacement } from './components/preview/ProductPreview';

afterEach(cleanup);

describe('preview math', () => {
  it('fits bounds, composes matrices, maps a photo and calibrates', () => {
    const f = fitBounds({ minX: 0, minY: 0, maxX: 100, maxY: 50 }, 220, 220, 10);
    expect(f.zoom).toBeCloseTo(2);
    expect(f.ox).toBeCloseTo(10);
    expect(f.oy).toBeCloseTo(60);
    const m = compose([2, 0, 0, 2, 10, 10], [1, 0, 0, 1, 5, 0]);
    expect(applyMatrix(m, { x: 1, y: 1 })).toEqual({ x: 22, y: 12 });
    // a 20×10 mm design centred on photo pixel (300,200) at 4 px/mm
    const pm = photoMatrix({ minX: 0, minY: 0, maxX: 20, maxY: 10 }, { x: 300, y: 200 }, 4, 0);
    expect(applyMatrix(pm, { x: 10, y: 5 })).toEqual({ x: 300, y: 200 });
    expect(applyMatrix(pm, { x: 20, y: 5 })).toEqual({ x: 340, y: 200 });
    expect(calibrate({ x: 0, y: 0 }, { x: 300, y: 400 }, 100)).toBe(5);
    expect(calibrate({ x: 0, y: 0 }, { x: 1, y: 0 }, 100)).toBeNull();
    expect(productName('T-shirt (front)')).toBe('T-shirt');
    expect(productName('Tişört (ön)')).toBe('Tişört');
    expect(productName('Handkerchief / napkin')).toBe('Handkerchief / napkin');
  });

  it('starts on a placement the design fits', () => {
    const tee = getGarment('tshirt-front')!;
    expect(bestPlacement(tee, { minX: 0, minY: 0, maxX: 90, maxY: 90 })).toBe('left-chest');
    expect(bestPlacement(tee, { minX: 0, minY: 0, maxX: 200, maxY: 120 })).toBe('centre-chest');
  });
});

function design(size: number): Design {
  const d = createMockEngine().mock.getDesign();
  d.objects = [makePathObject(rectanglePath({ x: -size / 2, y: -size / 2 }, { x: size / 2, y: size / 2 }), 2, 'Patch')];
  return d;
}

describe('product preview dialog', () => {
  it('opens from the View menu action, shows placements and the fits / too-large hint', async () => {
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: design(90) })} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    await screen.findAllByText('Patch');
    fireEvent.click(await screen.findByRole('button', { name: 'Preview on product' }));
    const dlg = await screen.findByRole('dialog', { name: 'Preview on product' });
    expect(within(dlg).getByRole('combobox', { name: 'Item' })).toBeTruthy();
    const placements = within(dlg).getByRole('radiogroup', { name: 'Placement' });
    expect(within(placements).getByRole('radio', { name: /Left chest/ }).getAttribute('aria-checked')).toBe('true');
    expect(within(dlg).getByRole('status').textContent).toMatch(/^Fits: the design is 90 × 90 mm/);
    // the back of the T-shirt
    fireEvent.click(within(dlg).getByRole('radio', { name: 'Back' }));
    await waitFor(() => expect(within(dlg).getByRole('radio', { name: /Back yoke|Full back/, checked: true })).toBeTruthy());
    // a cap: too large, with the scale that would fit
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Item' }), { target: { value: 'cap-front' } });
    await waitFor(() => expect(within(dlg).getByRole('status').textContent).toMatch(/Too large for this placement.*61 %/));
    // fabric colour
    const navy = within(dlg).getByRole('radio', { name: 'Navy' });
    fireEvent.click(navy);
    expect(navy.getAttribute('aria-checked')).toBe('true');
    // own photo mode
    fireEvent.click(within(dlg).getByRole('radio', { name: 'My photo' }));
    expect(within(dlg).getAllByRole('button', { name: /Choose a photo/ }).length).toBeGreaterThan(0);
  });
});

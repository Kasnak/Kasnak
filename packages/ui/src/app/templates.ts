// Starter templates shown on first launch (PLAN §9.3), built from ordinary objects.

import type { TFunction } from 'i18next';
import { defaultFill, defaultSatin, defaultTextSpec, newObject, type KObject, type Thread } from '@kasnak/engine-api';
import { translation } from '../lib/geometry';
import { borderRing, ellipsePath, heartPath, starPath } from '../lib/shapes';

export interface Template {
  id: 'nameArc' | 'heart' | 'starPatch';
  palette: Thread[];
  objects: KObject[];
}

export function buildTemplates(t: TFunction): Template[] {
  // name on an arc + a small star
  const nameArc: Template = (() => {
    const palette: Thread[] = [
      { color: '#1f3a93', name: t('colors.navy') },
      { color: '#e0a526', name: t('colors.gold') },
    ];
    const text = newObject(
      {
        type: 'text',
        ...defaultTextSpec(),
        text: t('templates.nameText'),
        height_mm: 14,
        baseline: { type: 'arc', radius: 45, clockwise: true },
      },
      { type: 'satin', ...defaultSatin() },
      0,
      t('templates.nameObj'),
    );
    text.transform = translation(0, 0);
    const star = newObject({ type: 'path', path: starPath({ x: -9, y: 12 }, { x: 9, y: 30 }, 5, 0.42) }, { type: 'fill', ...defaultFill(), angle_deg: 30 }, 1, t('shapes.star'));
    return { id: 'nameArc', palette, objects: [text, star] };
  })();

  // heart with a satin border
  const heart: Template = (() => {
    const palette: Thread[] = [
      { color: '#e8475f', name: t('colors.rose') },
      { color: '#8e1b2e', name: t('colors.wine') },
    ];
    const shape = heartPath({ x: 0, y: 0 }, 70);
    const fill = newObject({ type: 'path', path: shape }, { type: 'fill', ...defaultFill(), angle_deg: 135 }, 0, t('templates.heartFill'));
    const border = newObject({ type: 'path', path: borderRing(shape, 3.5) }, { type: 'satin', ...defaultSatin() }, 1, t('templates.heartBorder'));
    return { id: 'heart', palette, objects: [fill, border] };
  })();

  // star patch: round fill, star fill, satin edge
  const starPatch: Template = (() => {
    const palette: Thread[] = [
      { color: '#1f3a93', name: t('colors.navy') },
      { color: '#f2c230', name: t('colors.yellow') },
      { color: '#d4a017', name: t('colors.gold') },
    ];
    const r = 40;
    const circle = ellipsePath({ x: -r, y: -r }, { x: r, y: r });
    const bg = newObject({ type: 'path', path: circle }, { type: 'fill', ...defaultFill(), angle_deg: 45 }, 0, t('templates.patchBg'));
    const star = newObject({ type: 'path', path: starPath({ x: -26, y: -27 }, { x: 26, y: 25 }, 5, 0.42) }, { type: 'fill', ...defaultFill(), angle_deg: 135 }, 1, t('shapes.star'));
    const edge = newObject({ type: 'path', path: borderRing(circle, 4) }, { type: 'satin', ...defaultSatin() }, 2, t('templates.patchEdge'));
    return { id: 'starPatch', palette, objects: [bg, star, edge] };
  })();

  return [nameArc, heart, starPatch];
}

// A small sample design for the dev harness.
import { defaultFill, defaultSatin, defaultTextSpec, newObject, type Design } from '@kasnak/engine-api';
import { borderRing, ellipsePath, heartPath, starPath } from '../src/lib/shapes';

export function buildDemoDesign(): Design {
  const circle = ellipsePath({ x: -42, y: -42 }, { x: 42, y: 42 });
  const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'KASNAK', height_mm: 12, baseline: { type: 'arc', radius: 30, clockwise: true } }, { type: 'satin', ...defaultSatin() }, 1, 'Title');
  text.transform = [1, 0, 0, 1, 0, -6];
  return {
    meta: { name: 'Demo patch', author: '', notes: '', created: null, modified: null },
    settings: { machine: 'generic-vp3', hoop: '120x115', fabric: 'woven-cotton', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: 1 },
    palette: [
      { color: '#1f3a93', name: 'Navy' },
      { color: '#f5f5f0', name: 'White' },
      { color: '#e8475f', name: 'Rose' },
      { color: '#f2c230', name: 'Yellow' },
    ],
    objects: [
      newObject({ type: 'path', path: circle }, { type: 'fill', ...defaultFill() }, 0, 'Background'),
      newObject({ type: 'path', path: heartPath({ x: 0, y: 18 }, 30) }, { type: 'fill', ...defaultFill(), angle_deg: 135 }, 2, 'Heart'),
      newObject({ type: 'path', path: starPath({ x: -30, y: 8 }, { x: -18, y: 20 }, 5, 0.42) }, { type: 'fill', ...defaultFill(), angle_deg: 90 }, 3, 'Star left'),
      newObject({ type: 'path', path: starPath({ x: 18, y: 8 }, { x: 30, y: 20 }, 5, 0.42) }, { type: 'fill', ...defaultFill(), angle_deg: 90 }, 3, 'Star right'),
      text,
      newObject({ type: 'path', path: borderRing(circle, 4) }, { type: 'satin', ...defaultSatin() }, 3, 'Edge'),
    ],
  };
}

import { expect, it } from 'vitest';
import { formatNum } from './format';

it('writes numbers near zero without a minus sign', () => {
  expect([-0.04, -0, 0.04, -0.06, -12.34].map((n) => formatNum(n, 'en'))).toEqual(['0', '0', '0', '-0.1', '-12.3']);
});

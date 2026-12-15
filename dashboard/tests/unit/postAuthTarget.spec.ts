import { describe, expect, it } from 'vitest';
import { postAuthTarget } from '@/utils/postAuthTarget';

describe('post-authentication destinations', () => {
  it('preserves the local route, query and fragment', () => {
    const path = '/repositories/detail?repo=acme%2Fapi#findings';
    expect(postAuthTarget(path)).toBe(path);
  });

  it.each([undefined, { path: '/teams' }, 'https://example.org/', '//example.org', '/\\example.org', '/\t/example.org'])(
    'falls back to overview for unsafe or ambiguous destinations %j',
    (value) => expect(postAuthTarget(value)).toBe('/')
  );
});

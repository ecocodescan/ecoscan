import { expect, test } from '@playwright/test';

test.describe('HTTPS & Post-Quantum TLS 1.3 Enforcement', () => {
  test('always loads over HTTPS in a secure context with Self-Certified Root CA TLS 1.3', async ({
    page
  }) => {
    const response = await page.goto('/');
    expect(response).not.toBeNull();
    expect(response?.status()).toBe(200);
    expect(page.url()).toMatch(/^https:\/\//);

    const isSecureContext = await page.evaluate(() => window.isSecureContext);
    expect(isSecureContext).toBe(true);

    const securityDetails = await response?.securityDetails();
    expect(securityDetails?.protocol).toBe('TLS 1.3');
    expect(securityDetails?.issuer).toContain('Ecoscan');
    expect(securityDetails?.issuer).toContain('Root CA');
  });
});

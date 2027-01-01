import { expect, test } from '@playwright/test'
for (const theme of ['dark', 'light']) {
  test(`uv project controls work in ${theme}`, async ({ page }) => {
    await page.goto(`/tests/fixtures/environments.html?theme=${theme}`)
    await expect(page.locator('.connection-pill').getByText('uv', { exact: true })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Remove Python package requests' })).toBeEnabled()
    await expect(page.getByRole('button', { name: 'Remove Python package urllib3' })).toBeDisabled()
    await page.getByRole('button', { name: 'Sync environment', exact: true }).click()
    expect(await page.evaluate(() => (window as unknown as {lastEnvironmentChange:{action:string}}).lastEnvironmentChange.action)).toBe('sync')
    expect(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)).toBe(false)
  })
  test(`new projects offer a provider choice in ${theme}`, async ({ page }) => {
    await page.goto(`/tests/fixtures/environments.html?theme=${theme}&new=true`)
    await expect(page.getByRole('button', { name: 'Create venv' })).toBeDisabled()
    await page.getByLabel('Environment manager').selectOption('uv')
    await page.getByRole('button', { name: 'Create uv' }).click()
    expect(await page.evaluate(() => (window as unknown as {lastEnvironmentChange:{manager:string}}).lastEnvironmentChange.manager)).toBe('uv')
  })
}

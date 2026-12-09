import { expect, test } from '@playwright/test';

test('browser mock: read a message, open the composer and the approval window', async ({ page, context }) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });

  await page.goto('/?mock=1');
  await expect(page.getByRole('heading', { name: 'Inbox' })).toBeVisible();
  await page.locator('[data-message-id="c-budget"]').click();
  await expect(page.getByRole('article', { name: 'Message' })).toContainText('Q4 budget review');
  await page.getByRole('button', { name: 'Summarize' }).click();
  // The reader never shows fixture summary text on a real thread.
  await expect(page.getByText('Sara asks two questions about the Q4 budget and needs a reply before Thursday.')).toHaveCount(0);

  await page.keyboard.press('c');
  await expect(page.getByPlaceholder('Write your message…')).toBeVisible();
  await page.getByPlaceholder('Type a name or address').fill('sara@bluteam.ir');
  await page.keyboard.press('Enter');
  await page.getByLabel('Subject').fill('Budget follow-up');
  await page.getByPlaceholder('Write your message…').fill('Here is the revised plan.');
  await page.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(page.getByText(/Sending… Undo/)).toBeVisible();

  const popupPromise = context.waitForEvent('page');
  await page.getByRole('button', { name: 'Review' }).click();
  const popup = await popupPromise;
  await popup.waitForLoadState('domcontentloaded');
  await expect(popup.getByText('Approval required')).toBeVisible();
  await expect(popup.getByRole('button', { name: /Deny/ })).toBeEnabled({ timeout: 4000 });
  await popup.getByRole('button', { name: /Deny/ }).click();
  await expect(popup.getByText('Denied by you')).toBeVisible();

  expect(errors).toEqual([]);
});

test('Persian, dark, compact shell renders', async ({ page }) => {
  await page.addInitScript(() => {
    const settings = { theme: 'dark', language: 'fa', density: 'compact' };
    localStorage.setItem('mailagent:settings:v1', JSON.stringify(settings));
    localStorage.setItem('mailagent:theme:v1', 'dark');
    localStorage.setItem('mailagent:language:v1', 'fa');
    localStorage.setItem('mailagent:density:v1', 'compact');
  });
  await page.goto('/?mock=1');
  await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
  await expect(page.locator('html')).toHaveClass(/dark/);
  await expect(page.locator('html')).toHaveAttribute('data-density', 'compact');
  await expect(page.getByRole('heading', { name: 'صندوق ورودی' })).toBeVisible();
});

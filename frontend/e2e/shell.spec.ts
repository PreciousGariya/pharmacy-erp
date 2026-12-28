import { expect, test } from '@playwright/test';
import { as, createMedicine, expectAccessible, main, signIn } from './support';

test('Ctrl+K goes to a page or searches, and only offers what the person may open', async ({ browser }) => {
    const [manager, cashier] = await Promise.all([as(browser, 'manager@asha.example'), as(browser, 'cashier@asha.example')]);
    await createMedicine(manager, 'PALETTE1');
    await expect(manager.getByRole('heading', { name: 'Needs attention' })).toBeVisible();
    await manager.keyboard.press('Control+K');
    const box = manager.getByRole('combobox', { name: 'Search or go to a page' });
    await box.fill('PALETTE1');
    await expectAccessible(manager);
    await manager.getByRole('option', { name: 'Search medicines for “PALETTE1”' }).click();
    await expect(manager.getByRole('row')).toHaveCount(2);
    await expect(manager.getByRole('row', { name: /Brand PALETTE1/ })).toBeVisible();

    await manager.getByRole('button', { name: 'Jump to…' }).click();
    await box.fill('purchase');
    await manager.keyboard.press('Enter');
    await expect(manager.getByRole('heading', { level: 1, name: 'Purchase orders' })).toBeVisible();

    await expect(cashier.getByRole('heading', { name: 'Needs attention' })).toBeVisible();
    await cashier.keyboard.press('Control+K');
    await cashier.getByRole('combobox', { name: 'Search or go to a page' }).fill('members');
    await expect(cashier.getByRole('option', { name: 'Members Set up', exact: true })).toHaveCount(0);
});

test('the home page shows sales by day, and a folded menu group stays folded', async ({ page }) => {
    await signIn(page, 'manager@birch.example');
    await expect(page.getByRole('heading', { name: 'Sales, last 14 days' })).toBeVisible();
    await expect(page.getByRole('button', { name: /invoices$/ })).toHaveCount(14);
    await expectAccessible(page);

    await main(page).getByRole('button', { name: 'Buy' }).click();
    await expect(main(page).getByRole('link', { name: 'Suppliers' })).toBeHidden();
    await page.reload();
    await expect(main(page).getByRole('link', { name: 'Medicines' })).toBeVisible();
    await expect(main(page).getByRole('link', { name: 'Suppliers' })).toBeHidden();
});

test('a new administrator is led through what is still missing', async ({ page }) => {
    await signIn(page, 'admin@birch.example');
    const guide = page.getByRole('region', { name: 'Set up your pharmacy' });
    await expect(guide.getByRole('listitem')).toHaveCount(3);
    await guide.getByRole('link', { name: /Add your company details/ }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Company' })).toBeVisible();
    await page.goBack();
    await guide.getByRole('button', { name: 'Hide' }).click();
    await expect(guide).toBeHidden();
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Needs attention' })).toBeVisible();
    await expect(guide).toBeHidden();
    await page.keyboard.press('Control+K');
    await page.getByRole('combobox', { name: 'Search or go to a page' }).fill('members');
    await expect(page.getByRole('option', { name: 'Members Set up', exact: true })).toBeVisible();
});

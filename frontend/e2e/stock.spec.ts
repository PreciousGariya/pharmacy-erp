import { expect, test } from '@playwright/test';
import { addMedicine, as, expectAccessible, open } from './support';

test('opening stock is submitted by one person, approved by another, then held back', async ({ browser }) => {
    const manager = await as(browser, 'manager@asha.example');
    await addMedicine(manager, 'Stockol 500', 'STOCKOL');
    await expect(manager.getByRole('row', { name: /Stockol 500/ })).toContainText('strip of 10');
    await expectAccessible(manager);

    const keeper = await as(browser, 'keeper@asha.example');
    await open(keeper, 'Counts and corrections');
    await keeper.getByRole('button', { name: 'New' }).click();
    const dialog = keeper.getByRole('dialog');
    await dialog.getByLabel('Kind').selectOption('opening');
    await dialog.getByLabel('Reason').fill('First day');
    await dialog.getByLabel('Add a medicine').fill('stockol');
    await dialog.getByRole('button', { name: /Stockol 500/ }).click();
    await dialog.getByLabel('Batch number').fill('st-1');
    await dialog.getByLabel('Expiry as printed').fill('08/2030');
    await dialog.getByLabel('MRP', { exact: true }).fill('49.50');
    await dialog.getByLabel('Quantity (tablet)').fill('230');
    await dialog.getByLabel('Cost per tablet').fill('3.25');
    await expectAccessible(keeper);
    await dialog.getByRole('button', { name: 'Submit for approval' }).click();
    await expect(keeper.getByText('Stockol 500 ST-1, saleable:')).toBeVisible();
    await expect(keeper.getByRole('button', { name: /Approve/ })).toHaveCount(0);

    await open(manager, 'Counts and corrections');
    await manager.getByRole('listitem').filter({ hasText: 'Stockol 500' }).getByRole('button', { name: /Approve/ }).click();
    await expect(manager.getByRole('listitem').filter({ hasText: 'Stockol 500' }).first()).toContainText('Approved');
    await expectAccessible(manager);

    await open(keeper, 'Stock');
    const row = keeper.getByRole('row', { name: /Stockol 500/ });
    await expect(row).toContainText('230 tablet');
    await expect(row).toContainText('31 Aug 2030');
    await row.getByRole('button', { name: /Move/ }).click();
    await dialog.getByLabel('Quantity (base units)').fill('30');
    await dialog.getByLabel('Reason').fill('Torn box');
    await dialog.getByRole('button', { name: 'Move' }).click();
    await expect(keeper.getByRole('row', { name: /Stockol 500.*Quarantine/ })).toContainText('30 tablet');
    await expectAccessible(keeper);
    await keeper.getByRole('button', { name: 'History of Stockol 500 ST-1' }).first().click();
    await expect(dialog.getByRole('row')).toHaveCount(4);
    await expect(dialog.getByText('Unit cost')).toHaveCount(0);
    await expectAccessible(keeper);
});

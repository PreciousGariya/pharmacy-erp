import { readFile } from 'node:fs/promises';
import { expect, test } from '@playwright/test';
import { addStock, as, call, createMedicine, expectAccessible, open } from './support';

test('an accountant reads a report, exports it and opens what is behind a figure', async ({ browser }) => {
    test.setTimeout(45_000);
    // Not Cedar: another test gives its accountant two-factor sign-in...
    const [manager, keeper, pharmacist, accountant] = await Promise.all(
        ['manager', 'keeper', 'pharmacist', 'accountant'].map((name) => as(browser, `${name}@asha.example`)),
    );
    const { id: medicine } = await createMedicine(manager!, 'REPORTOL');
    await addStock(keeper!, manager!, 'REPORTOL', { batch_no: 'RP-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);
    const { units } = await call(pharmacist!, 'GET', `/medicines/${medicine}`);
    const unit_id = units.find((unit: { name: string }) => unit.name === 'strip').id;
    await call(pharmacist!, 'POST', '/sales', {
        items: [{ medicine_id: medicine, unit_id, quantity: 2 }],
        expected_total: '100.00',
        payments: [{ mode: 'upi', amount: '100.00', reference: 'UPI-1' }],
    });

    await open(accountant!, 'Reports');
    await accountant!.getByLabel('Report', { exact: true }).selectOption('Sales and margin by medicine');
    const row = accountant!.getByRole('row', { name: /REPORTOL/ });
    await expect(row).toContainText('₹100.00');
    await expect(accountant!.getByRole('columnheader', { name: 'Margin', exact: true })).toBeVisible();
    await expectAccessible(accountant!);

    await accountant!.getByRole('button', { name: 'Export to CSV' }).click();
    const link = accountant!.getByRole('link', { name: 'Download Sales and margin by medicine, CSV' });
    await expect(link).toBeVisible({ timeout: 15_000 });
    await expectAccessible(accountant!);
    const [download] = await Promise.all([accountant!.waitForEvent('download'), link.click()]);
    expect(download.suggestedFilename()).toMatch(/^sales_by_medicine-.*\.csv$/);
    expect(await readFile(await download.path(), 'utf8')).toContain('REPORTOL');

    await accountant!.getByLabel('Report', { exact: true }).selectOption('Invoices and credit notes');
    await accountant!.getByRole('table').getByRole('link').first().click();
    await expect(accountant!.getByRole('article', { name: 'Receipt' })).toBeVisible();

    // A manager reads reports but may not take them away...
    await open(manager!, 'Reports');
    await expect(manager!.getByRole('table')).toBeVisible();
    await expect(manager!.getByRole('button', { name: 'Export to CSV' })).toHaveCount(0);
});

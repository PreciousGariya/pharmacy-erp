import { expect, test } from '@playwright/test';
import { as, createMedicine, expectAccessible, open } from './support';

const header = 'sku,pack,batch_no,expiry,quantity,loose,cost,mrp';
const file = (...lines: string[]) => ({
    name: 'stock.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from([header, ...lines].join('\r\n')),
});

test('a keeper imports opening stock and a manager approves all of it', async ({ browser }) => {
    const [keeper, manager] = await Promise.all([as(browser, 'keeper@asha.example'), as(browser, 'manager@asha.example')]);
    await createMedicine(manager, 'OPEN1');
    await open(keeper, 'Counts and corrections');
    await keeper.getByRole('button', { name: 'Import opening stock' }).click();
    const dialog = keeper.getByRole('dialog');
    const lines = Array.from({ length: 25 }, (_, n) => `OPEN1,strip,OP${n},08/2030,2,3,20,50`);

    await dialog.getByLabel('CSV file').setInputFiles(file(...lines, 'OPEN1,,OP99,08/2030,2,,20,50'));
    await expect(dialog.getByRole('status')).toContainText('1 problem in 26 batches');
    await expect(dialog.getByRole('row', { name: /^27 pack Say which pack/ })).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Submit batches' })).toBeDisabled();
    await expectAccessible(keeper);

    await dialog.getByLabel('CSV file').setInputFiles(file(...lines));
    // 25 times 23 tablets at 2.00...
    await expect(dialog.getByRole('status')).toContainText('They cost ₹1,150.00 together.');
    await expectAccessible(keeper);
    await dialog.getByRole('button', { name: 'Submit 25 batches' }).click();
    await expect(dialog).toBeHidden();
    await expect(keeper.getByText('25 batches submitted. Someone else must approve them.')).toBeVisible();

    await open(manager, 'Counts and corrections');
    const submission = manager.getByRole('listitem').filter({ hasText: 'Opening stock from a file' }).first();
    await expect(submission.getByText('OP24')).toBeHidden();
    await submission.getByRole('button', { name: 'Show all 25 lines' }).click();
    await expect(submission.getByText('OP24')).toBeVisible();
    await submission.getByRole('button', { name: /^Approve opening/ }).click();
    await expect(submission).toContainText('approved', { ignoreCase: true });
});

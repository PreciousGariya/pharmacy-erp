import { expect, test } from '@playwright/test';
import { as, expectAccessible, open } from './support';

const header = 'sku,name,form,classification,gst_rate,base_unit,pack_1,pack_1_quantity';
const file = (...lines: string[]) => ({
    name: 'medicines.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from([header, ...lines].join('\r\n')),
});

test('a manager imports medicines after correcting the file', async ({ browser }) => {
    const page = await as(browser, 'manager@asha.example');
    await open(page, 'Medicines');
    await page.getByRole('button', { name: 'Import' }).click();
    const dialog = page.getByRole('dialog');

    const template = page.waitForEvent('download');
    await dialog.getByRole('link', { name: 'template' }).click();
    expect((await template).suggestedFilename()).toBe('medicine-import-template.csv');

    await dialog.getByLabel('CSV file').setInputFiles(
        file('IMP-1,Import One,tablet,over_the_counter,12,tablet,strip,10', 'IMP-1,Import Two,tablet,,12%,tablet,strip,10'),
    );
    await expect(dialog.getByRole('status')).toContainText('2 problems in 2 medicines');
    await expect(dialog.getByRole('row', { name: '3 sku "IMP-1" is also on line 2.' })).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Add medicines' })).toBeDisabled();
    await expectAccessible(page);

    await dialog.getByLabel('CSV file').setInputFiles(
        file('IMP-1,Import One,tablet,over_the_counter,12,tablet,strip,10', 'IMP-2,Import Two,tablet,,12,tablet,strip,10'),
    );
    await expect(dialog.getByRole('status')).toContainText('1 without a class');
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Add 2 medicines' }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText('2 medicines added.')).toBeVisible();

    await page.getByLabel('Search').fill('Import Two');
    await page.getByRole('button', { name: 'Search' }).click();
    await expect(page.getByRole('row', { name: /Import Two/ })).toContainText('unclassified', { ignoreCase: true });
});

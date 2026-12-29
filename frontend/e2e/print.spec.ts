import { expect, type Page, test } from '@playwright/test';
import { inWords } from '../src/lib/paper';
import { addStock, as, call, createMedicine, expectAccessible, open } from './support';

/** The size in millimetres of each page that would come out of the printer. */
async function printedPages(page: Page) {
    const pdf = (await page.pdf({ preferCSSPageSize: true })).toString('latin1');

    return [...pdf.matchAll(/\/MediaBox\s*\[\s*0 0 ([\d.]+) ([\d.]+)\s*\]/g)].map((box) =>
        box.slice(1).map((points) => Math.round((Number(points) * 25.4) / 72)),
    );
}

test('amounts are spelled out the Indian way', () => {
    expect(inWords('0.0000')).toBe('Rupees zero only');
    expect(inWords('100.05')).toBe('Rupees one hundred and five paise only');
    expect(inWords('1250.5000')).toBe('Rupees one thousand two hundred fifty and fifty paise only');
    expect(inWords('12345678.99')).toBe(
        'Rupees one crore twenty-three lakh forty-five thousand six hundred seventy-eight and ninety-nine paise only',
    );
});

test('a sale prints as a receipt or an invoice, and a return as a credit note', async ({ browser }) => {
    const [manager, keeper, pharmacist] = await Promise.all(
        ['manager', 'keeper', 'pharmacist'].map((name) => as(browser, `${name}@birch.example`)),
    );
    const medicine = await createMedicine(manager!, 'PRINTOL');
    await addStock(keeper!, manager!, 'PRINTOL', { batch_no: 'PR-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 600);

    // From the counter, without leaving it...
    await open(pharmacist!, 'Point of sale');
    await pharmacist!.evaluate(() => {
        window.print = () => document.body.setAttribute('data-printed', document.title);
    });
    await pharmacist!.getByLabel('Scan or search').fill('890PRINTOL');
    await pharmacist!.keyboard.press('Enter');
    // The drawer belongs to the test that counts it...
    await pharmacist!.getByLabel('Paid by').selectOption('upi');
    await pharmacist!.getByLabel('Reference').fill('UPI-O');
    await expect(pharmacist!.getByRole('button', { name: 'Take ₹50.00' })).toBeEnabled();
    await pharmacist!.keyboard.press('F9');
    const sold = pharmacist!.getByRole('status').filter({ hasText: 'Sold' });
    const number = await sold.locator('strong').first().innerText();
    await expectAccessible(pharmacist!);
    await pharmacist!.keyboard.press('F4');
    await expect(pharmacist!.locator('body')).toHaveAttribute('data-printed', `Invoice ${number}`);
    const roll = await printedPages(pharmacist!);
    expect(roll).toHaveLength(1);
    expect(roll[0]![0]).toBe(80);
    await pharmacist!.emulateMedia({ media: 'print' });
    await expect(pharmacist!.getByLabel('Receipt').getByText('Total')).toBeVisible();
    await expect(pharmacist!.getByLabel('Scan or search')).toBeHidden();
    await pharmacist!.emulateMedia({ media: null });

    // Fifty lines need more than one sheet, and one long receipt...
    const sale = await call(pharmacist!, 'POST', '/sales', {
        items: Array.from({ length: 50 }, () => ({ medicine_id: medicine.id, unit_id: medicine.units[1].id, quantity: 1 })),
        expected_total: '2500.00',
        customer_name: 'A Buyer',
        payments: [{ mode: 'upi', amount: '2500.00', reference: 'UPI-P' }],
    });
    await pharmacist!.goto(`/sales/${sale.id}`);
    await expect(pharmacist!.getByRole('article', { name: 'Receipt' })).toBeVisible();
    const long = await printedPages(pharmacist!);
    expect(long).toHaveLength(1);
    expect(long[0]![1]).toBeGreaterThan(400);
    await pharmacist!.getByLabel('Paper').selectOption('A4 sheet');
    const invoice = pharmacist!.getByRole('article', { name: 'Invoice' });
    await expect(invoice).toContainText('Rupees two thousand five hundred only');
    await expect(invoice).toContainText('Trial invoice, not a tax invoice');
    await expectAccessible(pharmacist!);
    const sheets = await printedPages(pharmacist!);
    expect(sheets.length).toBeGreaterThan(1);
    expect(sheets.every(([width, height]) => width === 210 && height === 297)).toBe(true);
    // Without the menu, the page has the whole width...
    await pharmacist!.emulateMedia({ media: 'print' });
    expect((await invoice.boundingBox())!.width).toBe(pharmacist!.viewportSize()!.width);
    await pharmacist!.emulateMedia({ media: null });

    // This computer remembers its paper, and the credit note shows only what came back...
    await call(manager!, 'POST', `/sales/${sale.id}/returns`, {
        reason: 'Not needed',
        lines: [{ sale_item_id: sale.items[0].id, quantity: 4, bucket: 'quarantine' }],
    });
    await pharmacist!.reload();
    await expect(invoice).toContainText('4 returned');
    await pharmacist!.getByLabel('Document').selectOption({ index: 1 });
    const note = pharmacist!.getByRole('article', { name: 'Credit note' });
    await expect(note).toContainText(`For ${sale.number}`);
    await expect(note).toContainText('Not needed');
    await expect(note).toContainText('Rupees twenty only');
    await expect(note.getByRole('table').first().getByRole('row')).toHaveCount(2);
    await pharmacist!.getByLabel('Paper').selectOption('A5 sheet, sideways');
    expect(await printedPages(pharmacist!)).toEqual([[210, 148]]);
    await expectAccessible(pharmacist!);
});

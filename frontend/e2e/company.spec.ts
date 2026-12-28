import { expect, test } from '@playwright/test';
import { addStock, as, call, createMedicine, expectAccessible, open, signIn } from './support';

const DOT = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
    'base64',
);

test('an administrator sets up the company and a receipt shows it', async ({ browser, page: owner }) => {
    // Cedar's own name is what the other tests look for, so it stays...
    await signIn(owner, 'admin@cedar.example');
    await open(owner, 'Company');
    const name = await owner.getByLabel('Company name').inputValue();
    await owner.getByLabel('Legal name').fill('Cedar Healthcare Private Limited');
    await owner.getByLabel('Registered address').fill('1 Demo Road, Demo City');
    await owner.getByLabel('GSTIN').fill('27ABC');
    await owner.getByRole('button', { name: 'Save' }).click();
    await expect(owner.getByLabel('GSTIN')).toHaveAttribute('aria-invalid', 'true');
    await expectAccessible(owner);

    await owner.getByLabel('GSTIN').fill('27abcde1234f1z5');
    await owner.getByLabel('PAN', { exact: true }).fill('ABCDE1234F');
    await owner.getByLabel('Note at the end').fill('Thank you for your visit');
    await owner.getByLabel('Choose a logo').setInputFiles({ name: 'logo.png', mimeType: 'image/png', buffer: DOT });
    await expect(owner.getByRole('img', { name: `Logo of ${name}` })).toBeVisible();
    // Changing the logo keeps what isn't saved yet...
    await expect(owner.getByLabel('PAN', { exact: true })).toHaveValue('ABCDE1234F');
    await owner.getByRole('button', { name: 'Save' }).click();
    await expect(owner.getByText('Saved. New invoices show it.')).toBeVisible();
    await expect(owner.getByLabel('GSTIN')).toHaveValue('27ABCDE1234F1Z5');
    await expectAccessible(owner);

    const [manager, keeper, cashier] = await Promise.all(
        ['manager', 'keeper', 'cashier'].map((person) => as(browser, `${person}@cedar.example`)),
    );
    const medicine = await createMedicine(manager!, 'COMP1');
    await addStock(keeper!, manager!, 'COMP1', { batch_no: 'C1', expiry: '08/2030', mrp: '50.00', price_quantity: 10 }, 20);
    await call(cashier!, 'POST', '/cash-shifts', { opening_cash: '0' }).catch(() => undefined);
    const sale = await call(cashier!, 'POST', '/sales', {
        items: [{ medicine_id: medicine.id, unit_id: medicine.units[1].id, quantity: 1 }],
        expected_total: '50.00',
        payments: [{ mode: 'upi', amount: '50.00', reference: 'UPI-C' }],
    });
    await cashier!.goto(`/sales/${sale.id}`);
    const receipt = cashier!.getByRole('article', { name: 'Receipt' });
    for (const text of ['Cedar Healthcare Private Limited', '1 Demo Road, Demo City', 'PAN ABCDE1234F', 'Thank you for your visit']) {
        await expect(receipt.getByText(text)).toBeVisible();
    }
    await expect(receipt.locator('img')).toHaveJSProperty('naturalWidth', 1);
    await expectAccessible(cashier!);
});

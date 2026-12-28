import { expect, test } from '@playwright/test';
import { addStock, as, createMedicine, expectAccessible, open, openShift } from './support';

const strip = (batch_no: string) => ({ batch_no, expiry: '08/2030', mrp: '50', price_quantity: 10 });

test('a cashier scans, holds, resumes and takes cash, and a manager takes goods back', async ({ browser }) => {
    const [manager, keeper, cashier] = await Promise.all(
        ['manager', 'keeper', 'cashier'].map((name) => as(browser, `${name}@asha.example`)),
    );
    await createMedicine(manager!, 'SCANOL');
    await addStock(keeper!, manager!, 'SCANOL', strip('SC-1'), 30);

    await openShift(cashier!, '100');
    await open(cashier!, 'Point of sale');
    const scanner = cashier!.getByLabel('Scan or search');
    await expect(scanner).toBeFocused();
    // Two scans, typed as fast as a scanner does...
    for (let scan = 1; scan <= 2; scan++) {
        await scanner.fill('890SCANOL');
        await cashier!.keyboard.press('Enter');
        await expect(cashier!.getByLabel('Quantity')).toHaveValue(String(scan));
    }
    const payment = cashier!.getByRole('form', { name: 'Payment' });
    await expect(payment.getByRole('button', { name: 'Take ₹100.00' })).toBeEnabled();
    await expect(cashier!.getByText('20 from batch SC-1')).toBeVisible();
    await cashier!.getByLabel('Quantity').fill('4');
    await expect(cashier!.getByRole('alert')).toContainText('There isn’t enough stock');
    await expect(payment.getByRole('button', { name: /^Take/ })).toBeDisabled();
    await cashier!.getByLabel('Quantity').fill('2');
    await expect(cashier!.getByText('20 from batch SC-1')).toBeVisible();
    await expectAccessible(cashier!);

    await cashier!.keyboard.press('F8');
    const dialog = cashier!.getByRole('dialog');
    await dialog.getByLabel('Name or token').fill('Token 7');
    await dialog.getByRole('button', { name: 'Hold' }).click();
    await expect(cashier!.getByText('The cart is empty.')).toBeVisible();
    // On a slow connection, nothing typed before the held cart arrives may get lost...
    await cashier!.route('**/api/v1/medicines/*', (route) => void setTimeout(() => route.continue(), 700), { times: 1 });
    await cashier!.getByRole('button', { name: 'Resume Token 7' }).click();

    await payment.getByLabel('Cash received').fill('200');
    await expect(payment.getByText('Change ₹100.00')).toBeVisible();
    // The sale happens, but its answer is lost. Paying again must not sell twice...
    await cashier!.route('**/api/v1/sales', async (route) => {
        await route.fetch();
        await route.abort();
    }, { times: 1 });
    await cashier!.keyboard.press('F9');
    await expect(payment.getByRole('alert')).toContainText('Can’t reach the server');
    await cashier!.keyboard.press('F9');
    await expect(cashier!.getByRole('status').filter({ hasText: 'Sold' })).toContainText('Change ₹100.00');
    await expect(cashier!.getByRole('button', { name: 'Resume Token 7' })).toHaveCount(0);

    await cashier!.getByRole('link', { name: 'Receipt' }).click();
    const receipt = cashier!.getByRole('article', { name: 'Receipt' });
    await expect(receipt).toContainText('Brand SCANOL');
    await expect(receipt).toContainText('GST 12% on ₹89.29');
    await expect(receipt).toContainText('Trial receipt, not a tax invoice');
    await expectAccessible(cashier!);
    await expect(cashier!.getByRole('button', { name: 'Take goods back' })).toHaveCount(0);
    await cashier!.emulateMedia({ media: 'print' });
    await expect(cashier!.getByRole('button', { name: 'Print' })).toBeHidden();
    await expect(cashier!.getByRole('navigation', { name: 'Main' })).toBeHidden();
    await expect(receipt).toBeVisible();

    await manager!.goto(new URL(cashier!.url()).pathname);
    await manager!.getByRole('button', { name: 'Take goods back' }).click();
    const back = manager!.getByRole('dialog');
    await back.getByLabel('Quantity (base units)').fill('10');
    await back.getByLabel('Reason').fill('Bought too many');
    await expectAccessible(manager!);
    await back.getByRole('button', { name: 'Take back' }).click();
    await expect(manager!.getByText('10 returned')).toBeVisible();
    await expect(manager!.getByText('−₹50.00')).toBeVisible();
    await open(keeper!, 'Stock');
    await expect(keeper!.getByRole('row', { name: /SC-1.*Quarantine/ })).toContainText('10 tablet');
    await expect(keeper!.getByRole('row', { name: /SC-1.*Saleable/ })).toContainText('10 tablet');
});

test('a pharmacist dispenses what a verified prescription allows', async ({ browser }) => {
    const [manager, keeper, pharmacist] = await Promise.all(
        ['manager', 'keeper', 'pharmacist'].map((name) => as(browser, `${name}@birch.example`)),
    );
    await createMedicine(manager!, 'RXOL', { classification: 'schedule_h', prescription_required: true });
    await addStock(keeper!, manager!, 'RXOL', strip('RX-1'), 100);

    await open(pharmacist!, 'Prescriptions');
    await pharmacist!.getByRole('button', { name: 'Record prescription' }).click();
    const dialog = pharmacist!.getByRole('dialog');
    await dialog.getByLabel('Patient', { exact: true }).fill('Test Patient');
    await dialog.getByLabel('Date on the prescription').fill('2026-01-02');
    await dialog.getByLabel('Prescriber').fill('Dr Demo');
    await dialog.getByLabel('Add a medicine').fill('rxol');
    await dialog.getByRole('button', { name: /Brand RXOL/ }).click();
    await dialog.getByLabel('Quantity (tablet)').fill('10');
    await expectAccessible(pharmacist!);
    await dialog.getByRole('button', { name: 'Save' }).click();
    // Another test records prescriptions in this tenant too...
    const saved = pharmacist!.getByRole('listitem').filter({ hasText: 'Test Patient' }).first();
    await saved.getByRole('button', { name: /^Verify RX-/ }).click();
    await expect(saved.getByText('Verified')).toBeVisible();
    const number = (await saved.getByRole('heading').innerText()).split(',')[0];
    await expectAccessible(pharmacist!);

    await open(pharmacist!, 'Point of sale');
    await pharmacist!.getByLabel('Scan or search').fill('rxol');
    await pharmacist!.getByRole('button', { name: /Brand RXOL/ }).click();
    await expect(pharmacist!.getByRole('alert')).toContainText('This needs a verified prescription');
    await pharmacist!.getByLabel('Verified prescription').selectOption({ label: `${number}, Test Patient` });
    await pharmacist!.getByLabel('Paid by').selectOption('upi');
    await pharmacist!.getByLabel('Reference').fill('UPI-1');
    await pharmacist!.getByRole('button', { name: 'Take ₹50.00' }).click();
    await expect(pharmacist!.getByRole('status').filter({ hasText: 'Sold' })).toBeVisible();
    await open(pharmacist!, 'Prescriptions');
    await expect(pharmacist!.getByText('10 of 10 tablet dispensed')).toBeVisible();
});

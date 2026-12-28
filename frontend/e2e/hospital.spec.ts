import { createHmac, randomUUID } from 'node:crypto';
import { type APIRequestContext, expect, test } from '@playwright/test';
import { addStock, as, call, createMedicine, expectAccessible, open } from './support';

/** A synthetic hospital: signs its requests as docs/adr/007-hospital-and-wholesale.md says. */
async function speak(request: APIRequestContext, key: string, secret: string, method: string, path: string, message?: unknown) {
    const body = message ? JSON.stringify(message) : '';
    const timestamp = String(Math.floor(Date.now() / 1000));
    const target = `/api/v1/integrations/hmis${path}`;
    const response = await request.fetch(target, {
        method,
        headers: {
            'Content-Type': 'application/json',
            'X-Integration-Key': key,
            'X-Timestamp': timestamp,
            'X-Signature': createHmac('sha256', secret).update(`${timestamp}.${method}.${target}.${body}`).digest('hex'),
        },
        data: body || undefined,
    });
    expect(response.ok(), await response.text()).toBe(true);

    return (await response.json()).data;
}

test('a hospital’s order is checked, dispensed on its account and charged once', async ({ browser, request }) => {
    test.setTimeout(60_000);
    const [admin, manager, keeper, pharmacist] = await Promise.all(
        ['admin', 'manager', 'keeper', 'pharmacist'].map((name) => as(browser, `${name}@cedar.example`)),
    );
    await createMedicine(manager!, 'HOSPOL');
    await addStock(keeper!, manager!, 'HOSPOL', { batch_no: 'HO-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);

    await open(admin!, 'Hospital systems');
    await admin!.getByRole('button', { name: 'Connect a hospital' }).click();
    await admin!.getByRole('dialog').getByLabel('Hospital').fill('City Hospital');
    await expectAccessible(admin!);
    await admin!.getByRole('dialog').getByRole('button', { name: 'Connect' }).click();
    await expect(admin!.getByRole('status').getByRole('definition')).toHaveCount(2);
    const [key, secret] = await admin!.getByRole('status').getByRole('definition').allTextContents();
    await expectAccessible(admin!);
    const [connection] = await call(admin!, 'GET', '/integrations');
    await call(manager!, 'PUT', `/customers/${connection.customer_id}`, {
        name: 'City Hospital', credit_limit: '1000', credit_days: 30, status: 'active',
    });

    await open(pharmacist!, 'Hospital systems');
    await pharmacist!.getByRole('button', { name: 'Medicine codes of City Hospital' }).click();
    await pharmacist!.getByLabel('The hospital’s code').fill('H-77');
    await pharmacist!.getByLabel('Medicine', { exact: true }).fill('hospol');
    await pharmacist!.getByRole('button', { name: /Brand HOSPOL/ }).click();
    await pharmacist!.getByRole('button', { name: 'Set code' }).click();
    await expect(pharmacist!.getByText('H-77 is Brand HOSPOL')).toBeVisible();
    await expectAccessible(pharmacist!);

    const send = (type: string, data: unknown, event_id: string = randomUUID()) =>
        speak(request, key!, secret!, 'POST', '/events', { event_id, type, data });
    await send('encounter.opened', {
        encounter_id: 'E-1', kind: 'ipd', patient_id: 'P-1', patient_name: 'Synthetic Inpatient', ward: 'Ward 3',
    });
    const order = {
        encounter_id: 'E-1', order_id: 'O-1', prescriber_name: 'Dr Demo', prescriber_registration: null, issued_on: '2026-01-02',
        items: [{ code: 'H-77', quantity: 20, dosage: '1-0-1' }],
    };
    // The hospital didn't get the answer and sends the order again...
    await send('order.placed', order, 'order-1');
    await send('order.placed', order, 'order-1');

    await open(pharmacist!, 'Hospital patients');
    await expect(pharmacist!.getByRole('heading', { name: 'Synthetic Inpatient' })).toBeVisible();
    await expect(pharmacist!.getByText(/Order RX-/)).toHaveCount(1);
    await expectAccessible(pharmacist!);
    await pharmacist!.getByRole('link', { name: /^Check RX-/ }).click();
    await pharmacist!.getByRole('button', { name: /^Verify RX-/ }).click();
    await expect(pharmacist!.getByText('Verified')).toBeVisible();
    await open(pharmacist!, 'Hospital patients');
    await pharmacist!.getByRole('link', { name: /^Dispense RX-/ }).click();
    await expect(pharmacist!.getByLabel('Quantity')).toHaveValue('2');
    await expect(pharmacist!.getByText('An inpatient of City Hospital')).toBeVisible();
    await expect(pharmacist!.getByLabel('Paid by')).toHaveValue('account');
    await expect(pharmacist!.getByRole('button', { name: 'Take ₹100.00' })).toBeEnabled();
    await expectAccessible(pharmacist!);
    await pharmacist!.getByRole('button', { name: 'Take ₹100.00' }).click();
    await pharmacist!.getByRole('link', { name: 'Receipt' }).click();
    await expect(pharmacist!.getByRole('article', { name: 'Receipt' })).toContainText(/Still to pay by .*₹100\.00/);

    const feed = await speak(request, key!, secret!, 'GET', '/feed?after=0');
    expect(feed).toHaveLength(1);
    expect(feed[0]).toMatchObject({ type: 'charge.posted', payload: { encounter_id: 'E-1', order_id: 'O-1', bill_to: 'hospital' } });
    expect(Number((await send('encounter.discharged', { encounter_id: 'E-1' })).net)).toBe(100);
    await open(pharmacist!, 'Hospital patients');
    await expect(pharmacist!.getByRole('heading', { name: 'Synthetic Inpatient' })).toHaveCount(0);
    await pharmacist!.getByLabel('Visits').selectOption('discharged');
    await pharmacist!.getByRole('button', { name: 'Search' }).click();
    await expect(pharmacist!.getByText(/Charge/)).toContainText('₹100.00');

    // The old secret ends with a new one, and everything ends with the connection...
    await admin!.getByRole('button', { name: 'New secret for City Hospital' }).click();
    await admin!.getByRole('dialog').getByRole('button', { name: 'Make a new secret' }).click();
    await expect(admin!.getByRole('status').getByRole('definition').last()).not.toHaveText(secret!);
    await admin!.getByRole('button', { name: 'Revoke City Hospital' }).click();
    await admin!.getByRole('dialog').getByRole('button', { name: 'Revoke' }).click();
    await expect(admin!.getByText('Revoked')).toBeVisible();
});

test('a ward gets goods from someone else, and a licensed firm buys wholesale', async ({ browser }) => {
    test.setTimeout(60_000);
    const [manager, keeper, pharmacist, ward] = await Promise.all(
        ['manager', 'keeper', 'pharmacist', 'ward'].map((name) => as(browser, `${name}@cedar.example`)),
    );
    await createMedicine(manager!, 'WARDOL');
    await addStock(keeper!, manager!, 'WARDOL', { batch_no: 'WA-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 200);

    await open(keeper!, 'Wards');
    const dialog = (page: typeof keeper) => page!.getByRole('dialog');
    await keeper!.getByRole('button', { name: 'Add ward' }).click();
    await dialog(keeper).getByLabel('Name').fill('Ward 3');
    await expectAccessible(keeper!);
    await dialog(keeper).getByRole('button', { name: 'Save' }).click();
    await expect(keeper!.getByRole('button', { name: 'Edit Ward 3' })).toBeVisible();

    await open(ward!, 'Wards');
    await ward!.getByRole('button', { name: 'Ask for goods' }).click();
    await dialog(ward).getByLabel('Add a medicine').fill('wardol');
    await dialog(ward).getByRole('button', { name: /Brand WARDOL/ }).click();
    await dialog(ward).getByLabel('Brand WARDOL (tablet)').fill('30');
    await expectAccessible(ward!);
    await dialog(ward).getByRole('button', { name: 'Send request' }).click();
    await expect(ward!.getByText('Asked for 30 tablet Brand WARDOL')).toBeVisible();
    await expect(ward!.getByRole('button', { name: /^Issue/ })).toHaveCount(0);

    await keeper!.reload();
    await keeper!.getByRole('button', { name: /^Issue WR-/ }).click();
    await dialog(keeper).getByLabel('Brand WARDOL (tablet)').fill('20');
    await dialog(keeper).getByRole('button', { name: 'Issue' }).click();
    await expect(keeper!.getByText('Issued 20 tablet Brand WARDOL, batch WA-1')).toBeVisible();
    await keeper!.getByRole('button', { name: /^Take back from WR-/ }).click();
    await dialog(keeper).getByLabel('Quantity (base units)').fill('5');
    await dialog(keeper).getByLabel('Reason').fill('Not needed');
    await expectAccessible(keeper!);
    await dialog(keeper).getByRole('button', { name: 'Take back' }).click();
    await expect(keeper!.getByText('5 came back')).toBeVisible();
    await expectAccessible(keeper!);

    await open(manager!, 'Medicines');
    await manager!.getByRole('button', { name: 'Wholesale prices of Brand WARDOL' }).click();
    await dialog(manager).getByRole('button', { name: 'Add price' }).click();
    await dialog(manager).getByLabel('From (tablet)').fill('100');
    await dialog(manager).getByLabel('Price', { exact: true }).fill('40');
    await expectAccessible(manager!);
    await dialog(manager).getByRole('button', { name: 'Save' }).click();
    await expect(dialog(manager)).toBeHidden();
    await open(manager!, 'Customers');
    await manager!.getByRole('button', { name: 'Add customer' }).click();
    await dialog(manager).getByLabel('Name').fill('Synthetic Traders');
    await dialog(manager).getByLabel('Credit limit').fill('5000');
    await dialog(manager).getByLabel('Days to pay').fill('30');
    await dialog(manager).getByLabel('Prices').selectOption('wholesale');
    await dialog(manager).getByLabel('Drug licence').fill('SYN-20B-1');
    await dialog(manager).getByLabel('Licence valid until').fill('2099-01-01');
    await expectAccessible(manager!);
    await dialog(manager).getByRole('button', { name: 'Save' }).click();
    await expect(manager!.getByRole('row', { name: /Synthetic Traders/ })).toContainText('Wholesale');

    await open(pharmacist!, 'Point of sale');
    await pharmacist!.getByLabel('Scan or search').fill('890WARDOL');
    await pharmacist!.keyboard.press('Enter');
    await pharmacist!.getByLabel('Customer account').fill('synthetic');
    await pharmacist!.keyboard.press('Enter');
    await pharmacist!.getByRole('button', { name: 'Synthetic Traders' }).click();
    await expect(pharmacist!.getByRole('alert')).toContainText('no wholesale price for this quantity');
    await pharmacist!.getByLabel('Quantity').fill('10');
    await pharmacist!.getByLabel('Paid by').selectOption('account');
    await expect(pharmacist!.getByRole('button', { name: 'Take ₹400.00' })).toBeEnabled();

    // On hold, the cart keeps its buyer and so its prices...
    await pharmacist!.keyboard.press('F8');
    await dialog(pharmacist).getByLabel('Name or token').fill('Traders');
    await dialog(pharmacist).getByRole('button', { name: 'Hold' }).click();
    await pharmacist!.getByRole('button', { name: 'Resume Traders' }).click();
    await pharmacist!.getByLabel('Paid by').selectOption('account');
    await expect(pharmacist!.getByRole('button', { name: 'Take ₹400.00' })).toBeEnabled();
    await expectAccessible(pharmacist!);
    await pharmacist!.getByRole('button', { name: 'Take ₹400.00' }).click();
    await pharmacist!.getByRole('link', { name: 'Receipt' }).click();
    const receipt = pharmacist!.getByRole('article', { name: 'Receipt' });
    await expect(receipt).toContainText('Buyer’s drug licence SYN-20B-1');
    await expectAccessible(pharmacist!);
});

import { expect, test } from '@playwright/test';
import { addStock, as, authenticatorCode, createMedicine, expectAccessible, main, open, signIn } from './support';

test('a stranger orders from the shop, staff accept, and the counter sells it', async ({ browser }) => {
    test.setTimeout(60_000);
    const [admin, manager, keeper, pharmacist] = await Promise.all(
        ['admin', 'manager', 'keeper', 'pharmacist'].map((name) => as(browser, `${name}@asha.example`)),
    );
    await createMedicine(manager!, 'WEBOL');
    await addStock(keeper!, manager!, 'WEBOL', { batch_no: 'WE-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);
    await createMedicine(manager!, 'WEBRX', { classification: 'schedule_h', prescription_required: true });

    await open(admin!, 'Online shop');
    await admin!.getByLabel('Address').fill('asha-main');
    await admin!.getByLabel('The shop is').selectOption({ label: 'Open to everyone' });
    await admin!.getByRole('button', { name: 'Save' }).click();
    await expect(admin!.getByText('Saved.')).toBeVisible();
    await expectAccessible(admin!);
    await open(manager!, 'Online shop');
    const offer = async (term: string) => {
        await manager!.getByLabel('Offer a medicine').fill(term);
        await manager!.getByRole('button', { name: new RegExp(`Brand ${term}`, 'i') }).click();
    };
    await offer('WEBRX');
    await expect(manager!.getByRole('alert')).toContainText('can’t be offered online');
    await offer('WEBOL');
    await expect(manager!.getByRole('button', { name: 'Stop offering Brand WEBOL' })).toBeVisible();

    const customer = await (await browser.newContext()).newPage();
    await customer.goto('/shop/nobody');
    await expect(customer.getByRole('heading', { name: 'This shop isn’t open' })).toBeVisible();
    await customer.goto('/shop/asha-main');
    await expect(customer.getByText('This shop is a trial')).toBeVisible();
    await customer.getByRole('button', { name: 'Add strip of 10 Brand WEBOL' }).click();
    await customer.getByLabel('Brand WEBOL, strip of 10').fill('2');
    await customer.getByLabel('Your name').fill('Synthetic Customer');
    await customer.getByLabel('Your phone').fill('90000 00000');
    await expectAccessible(customer);
    await customer.getByRole('button', { name: 'Send the order' }).click();
    await expect(customer.getByRole('status')).toContainText('hasn’t answered yet');
    await expectAccessible(customer);
    // The address brings them back...
    await customer.reload();
    await expect(customer.getByRole('heading', { name: /^Order WO-/ })).toBeVisible();

    await pharmacist!.goto('/');
    await pharmacist!.getByRole('link', { name: /online orders to answer/ }).click();
    await expect(pharmacist!.getByRole('heading', { name: /Synthetic Customer/ })).toBeVisible();
    await expectAccessible(pharmacist!);
    await pharmacist!.getByRole('button', { name: /^Accept WO-/ }).click();
    await customer.getByRole('button', { name: 'Check again' }).click();
    await expect(customer.getByRole('status')).toContainText('It’s ready');

    await pharmacist!.getByRole('link', { name: /^Sell WO-/ }).click();
    await expect(pharmacist!.getByLabel('Customer name')).toHaveValue('Synthetic Customer');
    await pharmacist!.getByLabel('Paid by').selectOption('upi');
    await pharmacist!.getByLabel('Reference').fill('UPI-77');
    await pharmacist!.getByRole('button', { name: 'Take ₹100.00' }).click();
    await expect(pharmacist!.getByRole('link', { name: 'Receipt' })).toBeVisible();
    await customer.getByRole('button', { name: 'Check again' }).click();
    await expect(customer.getByRole('status')).toContainText('You’ve collected this order');
    await expect(customer.getByRole('button', { name: 'Cancel the order' })).toHaveCount(0);
});

test('an operator with two-factor sign-in adds a pharmacy, limits it and suspends it', async ({ page }) => {
    test.setTimeout(45_000);
    await signIn(page, 'operator@service.example');
    await main(page).getByRole('link', { name: 'Service' }).click();
    await expect(page.getByRole('alert').first()).toContainText('Turn on two-factor sign-in first');
    await page.goto('/security');
    await page.getByLabel('Your password').fill('demo-password-1');
    await page.getByRole('button', { name: 'Continue' }).click();
    await page.getByRole('button', { name: 'Set it up' }).click();
    await page.getByLabel('Code').fill(authenticatorCode(await page.locator('code').innerText()));
    await page.getByRole('button', { name: 'Turn on' }).click();
    await expect(page.getByRole('list', { name: 'Recovery codes' })).toBeVisible();

    await open(page, 'Service');
    await expect(page.getByRole('row', { name: /Asha Medicals/ })).toContainText('Complete');
    await expectAccessible(page);
    const dialog = page.getByRole('dialog');
    await page.getByRole('button', { name: 'Add plan' }).click();
    await dialog.getByLabel('Name').fill('Starter');
    await dialog.getByLabel('Most branches').fill('1');
    await dialog.getByLabel('Wholesale').check();
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Branches: 1. Members: no limit.')).toBeVisible();

    await page.getByRole('button', { name: 'Add pharmacy' }).click();
    await dialog.getByLabel('Pharmacy').fill('Dawn Pharmacy');
    await dialog.getByLabel('Short name').fill('dawn');
    await dialog.getByLabel('Administrator', { exact: true }).fill('Dawn Admin');
    await dialog.getByLabel('Administrator’s email').fill('admin@dawn.example');
    await dialog.getByLabel('Plan').selectOption({ label: 'Starter' });
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Save' }).click();
    const row = page.getByRole('row', { name: /Dawn Pharmacy/ });
    await expect(row).toContainText('Starter');
    await page.getByRole('button', { name: 'Change Dawn Pharmacy' }).click();
    await dialog.getByLabel('Status').selectOption('suspended');
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(row).toContainText('Suspended');
});

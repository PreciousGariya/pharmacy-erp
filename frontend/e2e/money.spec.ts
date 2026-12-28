import { expect, test } from '@playwright/test';
import { addStock, as, call, createMedicine, expectAccessible, open, openShift } from './support';

test('a sale on account is paid, refunded and counted, and the books agree', async ({ browser }) => {
    test.setTimeout(45_000);
    // Birch: its own numbers and shifts, away from the other tests' cashier...
    const [manager, keeper, cashier, accountant] = await Promise.all(
        ['manager', 'keeper', 'cashier', 'accountant'].map((name) => as(browser, `${name}@birch.example`)),
    );
    await createMedicine(manager!, 'CREDOL');
    await addStock(keeper!, manager!, 'CREDOL', { batch_no: 'CR-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);

    await open(accountant!, 'Customers');
    await accountant!.getByRole('button', { name: 'Add customer' }).click();
    const dialog = (page: typeof accountant) => page!.getByRole('dialog');
    await dialog(accountant).getByLabel('Name').fill('Clinic One');
    await dialog(accountant).getByLabel('Credit limit').fill('150');
    await expectAccessible(accountant!);
    await dialog(accountant).getByRole('button', { name: 'Save' }).click();
    await expect(accountant!.getByRole('row', { name: /Clinic One/ })).toContainText('₹150.00');

    // Without a shift, cash is refused and the cashier is shown where to open one...
    await open(cashier!, 'Point of sale');
    await cashier!.getByRole('link', { name: 'Open your cash shift' }).click();
    await openShift(cashier!, '100');
    await expectAccessible(cashier!);
    await open(cashier!, 'Point of sale');
    await cashier!.getByLabel('Scan or search').fill('890CREDOL');
    await cashier!.keyboard.press('Enter');
    await cashier!.getByLabel('Quantity').fill('3');
    await cashier!.getByLabel('Customer account').fill('clinic');
    await cashier!.keyboard.press('Enter');
    await cashier!.getByRole('button', { name: 'Clinic One' }).click();
    const payment = cashier!.getByRole('form', { name: 'Payment' });
    await payment.getByLabel('Paid by').selectOption('account');
    await expect(payment.getByRole('button', { name: 'Take ₹150.00' })).toBeEnabled();
    await expectAccessible(cashier!);
    await payment.getByRole('button', { name: 'Take ₹150.00' }).click();
    await cashier!.getByRole('link', { name: 'Receipt' }).click();
    await expect(cashier!.getByRole('article', { name: 'Receipt' })).toContainText(/Still to pay by .*₹150\.00/);
    const sale = new URL(cashier!.url()).pathname;

    await open(cashier!, 'Customers');
    await cashier!.getByRole('link', { name: 'Clinic One' }).click();
    await cashier!.getByRole('button', { name: 'Receive money' }).click();
    await expect(dialog(cashier).getByLabel('Amount')).toHaveValue('150.00');
    await dialog(cashier).getByLabel('Amount').fill('170');
    await expect(dialog(cashier).getByRole('list', { name: 'What this settles' })).toContainText('₹150.00 for MAIN-');
    await expectAccessible(cashier!);
    // The payment happens, but its answer is lost. Sending it again must not take money twice...
    await cashier!.route('**/api/v1/payments', async (route) => {
        await route.fetch();
        await route.abort();
    }, { times: 1 });
    await dialog(cashier).getByRole('button', { name: 'Record' }).click();
    await expect(dialog(cashier).getByRole('alert')).toContainText('Can’t reach the server');
    await dialog(cashier).getByRole('button', { name: 'Record' }).click();
    await expect(cashier!.getByText('Advance ₹20.00 over all branches.')).toBeVisible();
    await expect(cashier!.getByText('Nothing is unpaid.')).toBeVisible();
    await expectAccessible(cashier!);

    // Goods come back, and the accountant refunds them from their own drawer...
    const id = sale.split('/').at(-1);
    const { items } = await call(manager!, 'GET', `/sales/${id}`);
    await call(manager!, 'POST', `/sales/${id}/returns`, {
        reason: 'Unopened',
        lines: [{ sale_item_id: items[0].id, quantity: 10, bucket: 'quarantine' }],
    });
    await openShift(accountant!, '80');
    await accountant!.goto(sale);
    await accountant!.getByRole('button', { name: /^Refund ₹50.00/ }).click();
    await dialog(accountant).getByRole('button', { name: 'Refund' }).click();
    await expect(accountant!.getByRole('article', { name: 'Receipt' })).toContainText('Refunded by Cash₹50.00');
    await expect(accountant!.getByRole('button', { name: /^Refund/ })).toHaveCount(0);

    // 100 + 170 in the drawer, less 30 to the bank. One rupee is missing...
    await open(cashier!, 'Cash shifts');
    await cashier!.getByRole('button', { name: 'Move cash' }).click();
    await dialog(cashier).getByLabel('Amount').fill('30');
    await dialog(cashier).getByLabel('Reason').fill('Evening deposit');
    await dialog(cashier).getByRole('button', { name: 'Record' }).click();
    await expect(dialog(cashier)).toBeHidden();
    await cashier!.getByRole('button', { name: 'Close shift' }).click();
    await dialog(cashier).getByLabel('Counted cash').fill('239');
    await dialog(cashier).getByRole('button', { name: 'Close shift' }).click();
    await expect(dialog(cashier).getByRole('alert')).toContainText('doesn');
    await dialog(cashier).getByLabel('Notes').fill('Wrong change');
    await dialog(cashier).getByRole('button', { name: 'Close shift' }).click();
    await expect(cashier!.getByText('Waiting for approval')).toBeVisible();
    await expect(cashier!.getByRole('button', { name: /^Accept/ })).toHaveCount(0);
    await open(manager!, 'Cash shifts');
    await expect(manager!.getByRole('row', { name: /Waiting for approval/ })).toContainText('-₹1.00');
    await manager!.getByRole('button', { name: /^Accept the shift/ }).click();
    await expect(manager!.getByText('Waiting for approval')).toHaveCount(0);

    // The advance pays part of a later sale...
    const [customer] = await call(cashier!, 'GET', '/customers?search=clinic');
    const [medicine] = await call(cashier!, 'GET', '/medicines?search=CREDOL');
    await call(cashier!, 'POST', '/sales', {
        items: [{ medicine_id: medicine.id, unit_id: medicine.units[1].id, quantity: 1, discount_percent: null }],
        customer_id: customer.id,
        expected_total: '50',
        payments: [],
    });
    await open(accountant!, 'Payments');
    await accountant!.getByRole('button', { name: 'Use the advance of Clinic One' }).click();
    await dialog(accountant).getByLabel('Unpaid invoice').selectOption({ index: 1 });
    await expect(dialog(accountant).getByLabel('Amount')).toHaveValue('20.00');
    await dialog(accountant).getByRole('button', { name: 'Settle' }).click();
    await expect(accountant!.getByRole('button', { name: /^Use the advance/ })).toHaveCount(0);
    await expectAccessible(accountant!);

    await open(accountant!, 'Books');
    const trial = accountant!.getByRole('table');
    await expect(trial.getByRole('row', { name: /^Receivable/ })).toContainText('₹30.00 Dr');
    await expect(trial.getByRole('row', { name: /^Cash differences/ })).toContainText('₹1.00 Dr');
    await accountant!.getByRole('button', { name: 'Add entry' }).click();
    await dialog(accountant).getByLabel('What for').fill('Shop rent');
    await dialog(accountant).getByLabel('Amount').first().fill('500');
    await expect(dialog(accountant).getByRole('button', { name: 'Save' })).toBeDisabled();
    await dialog(accountant).getByLabel('Amount').last().fill('500');
    await expectAccessible(accountant!);
    await dialog(accountant).getByRole('button', { name: 'Save' }).click();
    await expect(trial.getByRole('row', { name: /^Expenses/ })).toContainText('₹500.00 Dr');
    await accountant!.getByRole('button', { name: 'Reverse Shop rent' }).click();
    await expect(trial.getByRole('row', { name: /^Expenses/ })).toContainText('₹0.00 Dr');
    await expect(accountant!.getByRole('alert')).toHaveCount(0);
    await expectAccessible(accountant!);
});

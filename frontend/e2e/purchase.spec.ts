import { expect, test } from '@playwright/test';
import { addMedicine, as, expectAccessible, open } from './support';

test('an order is approved, arrives with free goods, is posted and invoiced', async ({ browser }) => {
    const buyer = await as(browser, 'buyer@birch.example');
    await addMedicine(buyer, 'Buyol 500', 'BUYOL');
    await open(buyer, 'Suppliers');
    await buyer.getByRole('button', { name: 'Add supplier' }).click();
    const form = buyer.getByRole('dialog');
    await form.getByLabel('Name').fill('Medi Traders');
    await form.getByLabel('GSTIN').fill('27abcde1234f1z5');
    await form.getByRole('button', { name: 'Save' }).click();
    await expect(buyer.getByRole('cell', { name: '27ABCDE1234F1Z5' })).toBeVisible();
    await expectAccessible(buyer);

    await open(buyer, 'Purchase orders');
    await buyer.getByRole('button', { name: 'New order' }).click();
    await form.getByLabel('Supplier').selectOption('Medi Traders');
    await form.getByLabel('Add a medicine').fill('buyol');
    await form.getByRole('button', { name: /Buyol 500/ }).click();
    await form.getByLabel('Packs').fill('10');
    await form.getByLabel('Price').fill('40');
    await expectAccessible(buyer);
    // The server gets the order, but its answer is lost. Sending it again must not order twice...
    await buyer.route('**/api/v1/purchase-orders', async (route) => {
        await route.fetch();
        await route.abort();
    }, { times: 1 });
    await form.getByRole('button', { name: 'Submit for approval' }).click();
    await expect(form.getByRole('alert')).toContainText('Can’t reach the server');
    await form.getByRole('button', { name: 'Submit for approval' }).click();
    await expect(buyer.getByText('Buyol 500: 10 × strip of 10')).toHaveCount(1);

    const manager = await as(browser, 'manager@birch.example');
    await open(manager, 'Purchase orders');
    await manager.getByRole('button', { name: /^Approve PO-MAIN/ }).click();
    await expect(manager.getByText('Approved')).toBeVisible();
    await expectAccessible(manager);

    const keeper = await as(browser, 'keeper@birch.example');
    await open(keeper, 'Goods received');
    await keeper.getByRole('button', { name: 'New receipt' }).click();
    const receipt = keeper.getByRole('dialog');
    await receipt.getByLabel('Order').selectOption({ index: 1 });
    await expect(receipt.getByLabel('Packs paid')).toHaveValue('10');
    await receipt.getByLabel('Packs free').fill('1');
    await receipt.getByLabel('Batch number').fill('bx-7');
    await receipt.getByLabel('Expiry as printed').fill('11/2029');
    await receipt.getByLabel('MRP per pack').fill('55');
    await expectAccessible(keeper);
    await receipt.getByRole('button', { name: 'Save draft' }).click();
    const saved = keeper.getByRole('listitem').filter({ hasText: 'BX-7' }).first();
    await saved.getByRole('button', { name: /^Post GRN-MAIN/ }).click();
    await expect(saved.getByText('Posted')).toBeVisible();
    await expectAccessible(keeper);
    await open(keeper, 'Stock');
    await expect(keeper.getByRole('row', { name: /BX-7/ })).toContainText('110 tablet');

    await open(buyer, 'Supplier invoices');
    await buyer.getByRole('button', { name: 'Enter invoice' }).click();
    await form.getByLabel('Supplier').selectOption('Medi Traders');
    await form.getByRole('checkbox', { name: /GRN-MAIN/ }).check();
    await form.getByLabel('Invoice number').fill('MT-77');
    await form.getByLabel('Invoice date').fill('2026-12-01');
    await form.getByLabel('Total with GST').fill('450');
    await form.getByRole('button', { name: 'Save' }).click();
    await expect(form.getByRole('alert')).toContainText('448');
    await form.getByLabel('Total with GST').fill('448');
    await form.getByRole('button', { name: 'Save' }).click();
    await expect(buyer.getByRole('row', { name: /MT-77/ })).toContainText('₹448.00');
    await expectAccessible(buyer);
});

import { expect, test } from '@playwright/test';
import { addMedicine, addStock, as, branchSwitcher, call, expectAccessible, main, open, signIn } from './support';

test('a branch asks for stock, another sends it, and it arrives in parts', async ({ browser }) => {
    const [admin, manager] = await Promise.all(['admin', 'manager'].map((name) => as(browser, `${name}@cedar.example`)));
    // A session of their own, because they change branch...
    const keeper = await (await browser.newContext()).newPage();
    await signIn(keeper, 'keeper@cedar.example');
    await expect(main(keeper)).toBeVisible();
    await addMedicine(manager!, 'Movol 500', 'MOVOL');
    await addStock(keeper, manager!, 'MOVOL', { batch_no: 'MV-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);
    // The keeper works in both branches...
    await call(admin!, 'POST', '/branches', { code: 'WEST', name: 'West branch' });
    const roles = await call(admin!, 'GET', '/roles');
    const members = await call(admin!, 'GET', '/members');
    const { id: role_id } = roles.find((role: { name: string }) => role.name === 'Storekeeper');
    const { id } = members.find((member: { email: string }) => member.email === 'keeper@cedar.example');
    await call(admin!, 'PATCH', `/members/${id}`, { roles: [{ role_id, branch_id: null }] });
    await keeper.reload();
    await branchSwitcher(keeper).selectOption('West branch');

    await open(keeper, 'Transfers');
    await keeper.getByRole('button', { name: 'Ask for stock' }).click();
    const dialog = keeper.getByRole('dialog');
    await dialog.getByLabel('From branch').selectOption('Main branch');
    await dialog.getByLabel('Add a medicine').fill('movol');
    await dialog.getByRole('button', { name: /Movol 500/ }).click();
    await dialog.getByLabel('Movol 500 (tablet)', { exact: true }).fill('40');
    await expectAccessible(keeper);
    await dialog.getByRole('button', { name: 'Send request' }).click();
    await expect(keeper.getByText('Movol 500: 40 tablet')).toBeVisible();

    await open(manager!, 'Transfers');
    await manager!.getByRole('button', { name: /^Approve/ }).click();
    await expect(manager!.getByText('Approved')).toBeVisible();
    await expect(manager!.getByRole('button', { name: /^Send/ })).toHaveCount(0);

    await branchSwitcher(keeper).selectOption('Main branch');
    await open(keeper, 'Transfers');
    await keeper.getByRole('button', { name: /^Send/ }).click();
    await expect(keeper.getByText('0 of 40 arrived')).toBeVisible();
    await expect(keeper.getByRole('button', { name: /^Receive/ })).toHaveCount(0);

    await branchSwitcher(keeper).selectOption('West branch');
    await open(keeper, 'Transfers');
    for (const [quantity, arrived] of [['25', '25 of 40'], ['15', '40 of 40']] as const) {
        await keeper.getByRole('button', { name: /^Receive/ }).click();
        await dialog.getByLabel('Arrived').fill(quantity);
        await expectAccessible(keeper);
        await dialog.getByRole('button', { name: 'Receive' }).click();
        await expect(keeper.getByText(`${arrived} arrived`)).toBeVisible();
    }
    await expect(keeper.getByRole('button', { name: /^Receive/ })).toHaveCount(0);
    await expectAccessible(keeper);
    await open(keeper, 'Stock');
    await expect(keeper.getByRole('row', { name: /MV-1/ })).toContainText('40 tablet');
});

import { expect, test } from '@playwright/test';
import { addStock, as, createMedicine, expectAccessible, open } from './support';

// Cedar: signing its branch off changes its receipts, and no other test sells there...
test('a branch is signed off, dispenses by its rules and fills its register', async ({ browser }) => {
    test.setTimeout(60_000);
    const [manager, keeper, pharmacist, owner] = await Promise.all(
        ['manager', 'keeper', 'pharmacist', 'compliance'].map((name) => as(browser, `${name}@cedar.example`)),
    );
    await createMedicine(manager!, 'HONEOL', { classification: 'schedule_h1', prescription_required: true });
    await addStock(keeper!, manager!, 'HONEOL', { batch_no: 'H-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 100);

    await open(owner!, 'Compliance');
    await expect(owner!.getByText(/^On trial/)).toBeVisible();
    await expectAccessible(owner!);
    const dialog = owner!.getByRole('dialog');
    await owner!.getByRole('button', { name: 'Add licence' }).click();
    await dialog.getByLabel('Kind of licence').fill('Retail');
    await dialog.getByLabel('Number').fill('TEST-1');
    await dialog.getByLabel('Valid from').fill('2026-01-01');
    await expectAccessible(owner!);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(owner!.getByText('Retail TEST-1')).toBeVisible();
    for (const area of ['Licensing', 'Classification', 'Tax', 'Pricing', 'Privacy', 'Stock safety', 'Register']) {
        await owner!.getByRole('button', { name: `Sign off ${area}`, exact: true }).click();
        await dialog.getByLabel('Official source and version').fill('Synthetic text 1');
        await dialog.getByLabel('Where it applies').fill('Test state');
        await dialog.getByLabel('What it means for this branch').fill('Synthetic');
        await dialog.getByLabel('Check again on').fill('2099-01-01');
        await dialog.getByLabel('Your qualification and registration').fill('Test pharmacist');
        await dialog.getByRole('button', { name: 'Sign', exact: true }).click();
        await expect(owner!.getByRole('button', { name: `Withdraw ${area}`, exact: true })).toBeVisible();
    }
    await expect(owner!.getByText(/^Signed off and licensed/)).toBeVisible();
    await owner!.getByRole('button', { name: 'Set rules for Schedule h1' }).click();
    await dialog.getByLabel('A scan').check();
    await dialog.getByLabel('Official source and version').fill('Synthetic text 1');
    await expectAccessible(owner!);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(owner!.getByText(/a verified prescription, a scan/)).toBeVisible();
    await expectAccessible(owner!);
    // The pharmacist sees how the branch stands, but can't sign...
    await open(pharmacist!, 'Compliance');
    await expect(pharmacist!.getByText(/^Signed off and licensed/)).toBeVisible();
    await expect(pharmacist!.getByRole('button', { name: /^Sign off / })).toHaveCount(0);

    await open(pharmacist!, 'Prescriptions');
    await pharmacist!.getByRole('button', { name: 'Record prescription' }).click();
    const record = pharmacist!.getByRole('dialog');
    await record.getByLabel('Patient', { exact: true }).fill('Test Patient');
    await record.getByLabel('Patient’s address').fill('Synthetic street 1');
    await record.getByLabel('Date on the prescription').fill('2026-01-02');
    await record.getByLabel('Prescriber').fill('Dr Demo');
    await record.getByLabel('Add a medicine').fill('honeol');
    await record.getByRole('button', { name: /Brand HONEOL/ }).click();
    await record.getByLabel('Quantity (tablet)').fill('10');
    await record.getByRole('button', { name: 'Save' }).click();
    // The hospital test records prescriptions here too...
    const paper = pharmacist!.getByRole('listitem').filter({ has: pharmacist!.getByRole('heading', { name: /Test Patient/ }) });
    await paper.getByRole('button', { name: /^Verify RX-/ }).click();
    await expect(paper.getByText('Verified')).toBeVisible();
    const number = (await paper.getByRole('heading').textContent())!.trim().split(',')[0]!;

    const sell = async () => {
        await open(pharmacist!, 'Point of sale');
        await pharmacist!.getByLabel('Scan or search').fill('890HONEOL');
        await pharmacist!.keyboard.press('Enter');
        await pharmacist!.getByLabel('Verified prescription').selectOption({ label: `${number}, Test Patient` });
    };
    await sell();
    await expect(pharmacist!.getByRole('alert')).toContainText('Add a scan of the prescription first');
    await open(pharmacist!, 'Prescriptions');
    const file = paper.getByLabel(/^Add a scan/);
    await file.setInputFiles({ name: 'rx.pdf', mimeType: 'application/pdf', buffer: Buffer.from('not a scan') });
    await expect(pharmacist!.getByRole('alert')).toBeVisible();
    await file.setInputFiles({ name: 'rx.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4\nsynthetic') });
    const scan = paper.getByRole('link', { name: /^Scan 1/ });
    const opened = await pharmacist!.request.get((await scan.getAttribute('href'))!);
    expect(await opened.text()).toBe('%PDF-1.4\nsynthetic');
    await expectAccessible(pharmacist!);

    await sell();
    await pharmacist!.getByLabel('Paid by').selectOption('upi');
    await pharmacist!.getByLabel('Reference').fill('UPI-9');
    await pharmacist!.getByRole('button', { name: 'Take ₹50.00' }).click();
    await pharmacist!.getByRole('link', { name: 'Receipt' }).click();
    const receipt = pharmacist!.getByRole('article', { name: 'Receipt' });
    await expect(receipt).toContainText('Tax invoice');
    await expect(receipt).not.toContainText('Trial receipt');

    await owner!.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Register' }).click();
    const line = owner!.getByRole('row', { name: /Brand HONEOL/ });
    await expect(line).toContainText('Synthetic street 1');
    await expect(line).toContainText('10 tablet');
    await expect(line).toContainText('Checked by Demo pharmacist');
    await expectAccessible(owner!);
});

test('expired stock is destroyed with approval, and a recall ends when no pack is left', async ({ browser }) => {
    test.setTimeout(45_000);
    const [manager, keeper] = await Promise.all(['manager', 'keeper'].map((name) => as(browser, `${name}@asha.example`)));
    await createMedicine(manager!, 'OLDOL', { reorder_level: 50 });
    await addStock(keeper!, manager!, 'OLDOL', { batch_no: 'OLD-1', expiry: '01/2026', mrp: '50', price_quantity: 10 }, 20);
    await createMedicine(manager!, 'BACKOL');
    await addStock(keeper!, manager!, 'BACKOL', { batch_no: 'BACK-1', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 30);

    await keeper!.goto('/');
    await expect(keeper!.getByRole('region', { name: 'Needs attention' })).toBeVisible();
    await expectAccessible(keeper!);
    await keeper!.getByRole('link', { name: /expired batch/ }).click();
    await expect(keeper!.getByRole('row', { name: /Brand OLDOL.*50/ }).last()).toContainText('0 tablet');
    await expectAccessible(keeper!);
    const destroy = async (name: string) => {
        await keeper!.getByRole('button', { name }).click();
        const dialog = keeper!.getByRole('dialog');
        await dialog.getByLabel('How and by whom').fill('Burned by a licensed firm');
        await expectAccessible(keeper!);
        await dialog.getByRole('button', { name: 'Submit for approval' }).click();
        await expect(keeper!.getByText(/waits for approval/)).toBeVisible();
        await open(manager!, 'Counts and corrections');
        await manager!.getByRole('button', { name: /^Approve disposal/ }).click();
        await expect(manager!.getByRole('button', { name: /^Approve disposal/ })).toHaveCount(0);
    };
    await destroy('Destroy Brand OLDOL OLD-1, saleable');
    await expect(manager!.getByText('Burned by a licensed firm')).toBeVisible();

    await open(manager!, 'Stock');
    await manager!.getByRole('row', { name: /BACK-1/ }).getByRole('button', { name: /^Block or recall/ }).click();
    const change = manager!.getByRole('dialog');
    await change.getByLabel('Status').selectOption('recalled');
    await change.getByLabel('Reason').fill('Maker’s letter');
    await change.getByLabel('Notice number').fill('NOTICE-7');
    await change.getByRole('button', { name: 'Save' }).click();
    await open(manager!, 'Recalls');
    await expectAccessible(manager!);
    await manager!.getByRole('link', { name: 'Brand BACKOL BACK-1' }).click();
    await expect(manager!.getByRole('heading', { name: 'Still here: 30 tablet' })).toBeVisible();
    await manager!.getByRole('button', { name: 'End recall' }).click();
    const end = manager!.getByRole('dialog');
    await end.getByLabel('Outcome').fill('All packs destroyed');
    await end.getByRole('button', { name: 'End recall' }).click();
    await expect(end.getByRole('alert')).toContainText('still in stock');
    await end.getByRole('button', { name: 'Cancel' }).click();
    await expectAccessible(manager!);

    const recall = manager!.url();
    await keeper!.goto('/expiry');
    await destroy('Destroy Brand BACKOL BACK-1, saleable');
    await keeper!.goto(new URL(recall).pathname);
    await keeper!.getByRole('button', { name: 'Add note' }).click();
    await keeper!.getByRole('dialog').getByLabel('Note').fill('Packs set aside');
    await keeper!.getByRole('dialog').getByRole('button', { name: 'Save' }).click();
    await expect(keeper!.getByText('Packs set aside')).toBeVisible();
    await manager!.goto(new URL(recall).pathname);
    await manager!.getByRole('button', { name: 'End recall' }).click();
    await end.getByLabel('Outcome').fill('All packs destroyed');
    await end.getByRole('button', { name: 'End recall' }).click();
    await expect(manager!.getByText(/^Completed/)).toBeVisible();
});

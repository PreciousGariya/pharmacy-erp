import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { addStock, as, call, createMedicine, expectAccessible, open } from './support';

const paper = (name: string) => fileURLToPath(new URL(`../../tests/fixtures/assistant/${name}`, import.meta.url));

// Birch, because the forms of the other tests expect no assistant...
test('the assistant fills in forms that people check, and is off until an administrator turns it on', async ({ browser }) => {
    test.setTimeout(90_000);
    const [admin, manager, keeper, pharmacist, buyer] = await Promise.all(
        ['admin', 'manager', 'keeper', 'pharmacist', 'buyer'].map((name) => as(browser, `${name}@birch.example`)),
    );
    await createMedicine(manager!, 'READOL', { reorder_level: 100 });
    await createMedicine(manager!, 'READRX', { classification: 'schedule_h', prescription_required: true });
    await call(buyer!, 'POST', '/suppliers', { name: 'Readers and Co', credit_days: 30, status: 'active' });

    await open(keeper!, 'Goods received');
    await keeper!.getByRole('button', { name: 'New receipt' }).click();
    await expect(keeper!.getByLabel('Store in')).not.toHaveValue('0');
    await expect(keeper!.getByLabel('Fill in from the supplier’s invoice')).toHaveCount(0);
    await keeper!.getByRole('button', { name: 'Cancel', exact: true }).click();

    await open(admin!, 'Assistant');
    await expect(admin!.getByText('What is sent goes to anthropic')).toBeVisible();
    for (const job of ['Read supplier invoices', 'Read prescriptions', 'Find a report from a question']) {
        await admin!.getByRole('checkbox', { name: job }).check();
    }
    await expectAccessible(admin!);
    await admin!.getByRole('button', { name: 'Save' }).click();
    await expect(admin!.getByText('Saved.')).toBeVisible();

    // An invoice becomes a draft, once a person has settled what is unclear...
    const receipt = keeper!.getByRole('dialog');
    await keeper!.getByRole('button', { name: 'New receipt' }).click();
    await receipt.getByLabel('Fill in from the supplier’s invoice').setInputFiles(paper('invoice-plain.pdf'));
    await expect(receipt.getByText('It can misread.')).toBeVisible();
    await expect(receipt.getByText('Choose the supplier. The invoice says Unknown Traders.')).toBeVisible();
    await expect(receipt.getByText('Not everything could be read')).toBeVisible();
    await expect(receipt.getByLabel('Batch number')).toHaveValue('RD-1');
    await expect(receipt.getByLabel('Packs free')).toHaveValue('1');
    await expect(receipt.getByLabel('Delivery note')).toHaveValue('S-77');
    await expectAccessible(keeper!);
    await receipt.getByLabel('Supplier', { exact: true }).selectOption({ label: 'Readers and Co' });
    await receipt.getByRole('button', { name: 'Save draft' }).click();
    await expect(receipt.getByRole('alert')).toContainText('Choose the medicine and the pack of every line');
    await receipt.getByRole('button', { name: 'Leave out Readolx syrup' }).click();
    await receipt.getByLabel('Pack', { exact: true }).selectOption({ label: 'strip of 10' });
    await receipt.getByRole('button', { name: 'Save draft' }).click();
    const saved = keeper!.getByRole('listitem').filter({ hasText: 'Readers and Co' }).first();
    await expect(saved).toContainText('Draft');
    await expect(saved).toContainText('10 + 1 free');

    // A prescription waits for the pharmacist's choice and then for their check...
    await open(pharmacist!, 'Prescriptions');
    await pharmacist!.getByRole('button', { name: 'Record prescription' }).click();
    const record = pharmacist!.getByRole('dialog');
    await record.getByLabel('Fill in from a scan').setInputFiles(paper('prescription-messy.png'));
    await expect(record.getByLabel('Patient', { exact: true })).toHaveValue('Synthetic Reader');
    await expectAccessible(pharmacist!);
    await record.getByRole('button', { name: 'Save' }).click();
    await expect(record.getByRole('alert')).toContainText('Say which medicine');
    await record.getByRole('group', { name: /Which medicine is/ }).getByRole('button', { name: 'Brand READRX', exact: true }).click();
    await expect(record.getByLabel('Dosage as written')).toHaveValue('1-0-1 x 5 days');
    await record.getByRole('button', { name: 'Save' }).click();
    const prescription = pharmacist!.getByRole('listitem').filter({ hasText: 'Synthetic Reader' }).first();
    await expect(prescription).toContainText('Recorded');
    await expect(prescription.getByRole('link', { name: /^Scan 1/ })).toBeVisible();

    // A question opens a report, and the forecast is one of them...
    const accountant = await as(browser, 'accountant@birch.example');
    await open(accountant, 'Reports');
    await accountant.getByLabel('What do you want to know?').fill('How much came in by UPI in December?');
    await accountant.getByRole('button', { name: 'Find the report' }).click();
    await expect(accountant.getByLabel('Report', { exact: true })).toHaveValue('payments_by_mode');
    await expect(accountant.getByLabel('From', { exact: true })).toHaveValue('2026-12-01');
    await expectAccessible(accountant);
    await addStock(keeper!, manager!, 'READOL', { batch_no: 'RD-2', expiry: '08/2030', mrp: '50', price_quantity: 10 }, 40);
    await open(buyer!, 'Reports');
    await buyer!.getByLabel('Report', { exact: true }).selectOption('Reorder forecast');
    // 100 is the level to reorder at, and 40 are in stock...
    await expect(buyer!.getByRole('row', { name: /READOL/ })).toContainText('60');
    await expectAccessible(buyer!);
});

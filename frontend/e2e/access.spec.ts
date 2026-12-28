import { expect, test } from '@playwright/test';

import { authenticatorCode, branchSwitcher, expectAccessible, main, signIn } from './support';

test('a session starts at the page you asked for, survives a reload and ends at sign out', async ({ page }) => {
    await page.goto('/branches');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectAccessible(page);

    await page.getByLabel('Email').fill('admin@asha.example');
    await page.getByLabel('Password').fill('wrong');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('alert')).toBeVisible();

    await page.getByLabel('Password').fill('demo-password-1');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: 'Branches' })).toBeVisible();

    await page.reload();
    await expect(page.getByRole('cell', { name: 'Main branch', exact: true })).toBeVisible();

    await page.getByRole('button', { name: 'Sign out' }).click();
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await page.goto('/branches');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});

test('signing in never leads to another site', async ({ page, baseURL }) => {
    await page.goto('/sign-in?next=//evil.example/');
    await page.getByLabel('Email').fill('admin@asha.example');
    await page.getByLabel('Password').fill('demo-password-1');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: 'Asha Medicals' })).toBeVisible();
    expect(new URL(page.url()).host).toBe(new URL(baseURL!).host);
});

test('an administrator manages branches, roles and members, and the audit trail shows it', async ({ page }) => {
    await signIn(page, 'admin@asha.example');
    await expect(page.getByRole('heading', { name: 'Asha Medicals' })).toBeVisible();
    await expectAccessible(page);

    await main(page).getByRole('link', { name: 'Branches' }).click();
    await page.getByRole('button', { name: 'Add branch' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Code').fill('main');
    await dialog.getByLabel('Name').fill('North branch');
    await dialog.getByRole('button', { name: 'Save' }).click();
    // The code is taken, so the dialog stays open with the reason...
    await expect(dialog.getByLabel('Code')).toHaveAttribute('aria-invalid', 'true');
    await expectAccessible(page);
    await dialog.getByLabel('Code').fill('NORTH');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('cell', { name: 'North branch', exact: true })).toBeVisible();
    await expect(branchSwitcher(page).locator('option', { hasText: 'North branch' })).toHaveCount(1);
    await expectAccessible(page);

    await main(page).getByRole('link', { name: 'Roles' }).click();
    await page.getByRole('button', { name: 'Add role' }).click();
    await dialog.getByLabel('Name').fill('Night auditor');
    await dialog.getByRole('group', { name: 'audit' }).getByLabel('view').check();
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('heading', { name: 'Night auditor' })).toBeVisible();
    await expectAccessible(page);

    await main(page).getByRole('link', { name: 'Members' }).click();
    await page.getByRole('button', { name: 'Add member' }).click();
    await dialog.getByLabel('Name').fill('Nila');
    await dialog.getByLabel('Email').fill('nila@asha.example');
    await dialog.getByLabel('Role 1', { exact: true }).selectOption('Night auditor');
    await dialog.getByLabel('Branch for role 1').selectOption('North branch');
    await expectAccessible(page);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('row', { name: /Nila/ })).toContainText('Night auditor, North branch');
    await expectAccessible(page);

    await main(page).getByRole('link', { name: 'Audit trail' }).click();
    await expect(page.getByRole('cell', { name: /member/ }).first()).toBeVisible();
    await expectAccessible(page);
});

test('a cashier sees only their own branch and no administration', async ({ page }) => {
    await signIn(page, 'cashier@asha.example');
    await expect(page.getByRole('heading', { name: 'Asha Medicals' })).toBeVisible();
    await expect(main(page).getByRole('link')).toHaveText(['Home', 'Point of sale', 'Sales', 'Online orders', 'Customers', 'Cash shifts', 'Medicines']);
    await expect(branchSwitcher(page).locator('option')).toHaveText(['Main branch']);

    await page.goto('/members');
    await expect(page).toHaveURL('/');
    // The server refuses too, whatever the page shows...
    expect((await page.request.get('/api/v1/members')).status()).toBe(403);
});

test('another tenant’s records stay out of reach', async ({ page }) => {
    await signIn(page, 'admin@birch.example');
    await main(page).getByRole('link', { name: 'Members' }).click();
    await expect(page.getByRole('cell', { name: 'admin@birch.example' })).toBeVisible();
    await expect(page.getByText('asha.example')).toHaveCount(0);
});

test('switching branch lasts across a reload', async ({ page }) => {
    await signIn(page, 'admin@birch.example');
    await main(page).getByRole('link', { name: 'Branches' }).click();
    await page.getByRole('button', { name: 'Add branch' }).click();
    await page.getByRole('dialog').getByLabel('Code').fill('EAST');
    await page.getByRole('dialog').getByLabel('Name').fill('East branch');
    await page.getByRole('dialog').getByRole('button', { name: 'Save' }).click();

    await branchSwitcher(page).selectOption('East branch');
    await main(page).getByRole('link', { name: 'Home' }).click();
    await expect(page.getByText('East branch (EAST)')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Protect it with two-factor sign-in' })).toBeVisible();
    await page.reload();
    await expect(page.getByText('East branch (EAST)')).toBeVisible();
});

test('the shell works from the keyboard and on a phone', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 700 });
    await signIn(page, 'admin@asha.example');
    await expect(page.getByRole('heading', { name: 'Asha Medicals' })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Asha Medicals' })).toBeVisible();

    await page.keyboard.press('Tab');
    await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.getByRole('button', { name: 'Menu' })).toBeFocused();
    await expect(main(page)).toBeHidden();
    await page.keyboard.press('Enter');
    await main(page).getByRole('link', { name: 'Members' }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: 'Members' })).toBeVisible();
    await expect(main(page)).toBeHidden();
    await expect(page.getByRole('main')).toBeFocused();
    await expect(page.getByRole('cell', { name: 'admin@asha.example', exact: true })).toBeVisible();
    await expectAccessible(page);
    // Only the table scrolls sideways, never the page...
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);
});

test('a reset link asks for a new password, and a bad one is refused', async ({ page }) => {
    await page.goto('/reset-password/bad-token?email=admin%40asha.example');
    await expect(page.getByLabel('Email')).toHaveValue('admin@asha.example');
    await expectAccessible(page);
    await page.getByLabel('New password', { exact: true }).fill('a-longer-password');
    await page.getByLabel('Repeat new password').fill('a-longer-password');
    await page.getByRole('button', { name: 'Set password' }).click();
    await expect(page.getByRole('alert')).toBeVisible();

    await page.goto('/forgot-password');
    await page.getByLabel('Email').fill('nobody@asha.example');
    await page.getByRole('button', { name: 'Send link' }).click();
    await expect(page.getByRole('status')).toContainText('nobody@asha.example');
});

test('two-factor sign-in is set up with an authenticator, then asked for', async ({ page }) => {
    await signIn(page, 'accountant@cedar.example');
    await expect(main(page)).toBeVisible();
    await page.goto('/security');
    await page.getByLabel('Your password').fill('demo-password-1');
    await page.getByRole('button', { name: 'Continue' }).click();
    await page.getByRole('button', { name: 'Set it up' }).click();
    await expect(page.getByRole('img', { name: /QR code/ })).toBeVisible();
    await expectAccessible(page);
    await page.getByLabel('Code').fill(authenticatorCode(await page.locator('code').innerText()));
    await page.getByRole('button', { name: 'Turn on' }).click();
    const codes = page.getByRole('list', { name: 'Recovery codes' }).getByRole('listitem');
    await expect(codes).toHaveCount(8);
    await expectAccessible(page);
    const recoveryCode = await codes.first().innerText();

    await page.getByRole('button', { name: 'Sign out' }).click();
    await signIn(page, 'accountant@cedar.example');
    await expect(page.getByRole('heading', { name: 'Enter your code' })).toBeVisible();
    await expectAccessible(page);
    await page.getByLabel('Code').fill('000000');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('alert')).toBeVisible();
    await page.getByLabel('Code').fill(recoveryCode);
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: 'Cedar Hospital Pharmacy' })).toBeVisible();
});

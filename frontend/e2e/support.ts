import { createHmac } from 'node:crypto';
import { existsSync, mkdirSync, renameSync } from 'node:fs';
import AxeBuilder from '@axe-core/playwright';
import { type Browser, type Page, expect } from '@playwright/test';

export async function signIn(page: Page, email: string, password = 'demo-password-1') {
    await page.goto('/sign-in');
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Sign in' }).click();
}

export async function expectAccessible(page: Page) {
    // A colour measured in mid-fade is neither the old nor the new one...
    await page.evaluate(() => Promise.allSettled(document.getAnimations().map((animation) => animation.finished)));
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map(({ id, nodes }) => [id, nodes.map((node) => node.html)])).toEqual([]);
}

export const main = (page: Page) => page.getByRole('navigation', { name: 'Main' });
export const branchSwitcher = (page: Page) => page.getByRole('combobox', { name: 'Branch', exact: true });

// One sign-in per person and run, because the server allows 30 a minute from one address. server.sh empties it...
const SESSIONS = 'node_modules/.e2e-sessions';

/**
 * Opens the app in its own browser window, signed in as a member of the demo staff. Other tests share the session, so
 * use `signIn` for someone who changes branch or signs out.
 */
export async function as(browser: Browser, email: string): Promise<Page> {
    const file = `${SESSIONS}/${email}.json`;
    const known = existsSync(file);
    const context = await browser.newContext({ storageState: known ? file : undefined });
    const page = await context.newPage();
    if (known) {
        await page.goto('/');
    } else {
        await signIn(page, email);
    }
    await expect(main(page)).toBeVisible();
    if (!known) {
        mkdirSync(SESSIONS, { recursive: true });
        // Renamed when it's whole, for a test that reads it at this moment...
        await context.storageState({ path: `${file}.${process.pid}` });
        renameSync(`${file}.${process.pid}`, file);
    }

    return page;
}

export async function open(page: Page, link: string) {
    await main(page).getByRole('link', { name: link, exact: true }).click();
    await expect(page.getByRole('heading', { level: 1, name: link })).toBeVisible();
}

export async function addMedicine(page: Page, name: string, sku: string) {
    await open(page, 'Medicines');
    await page.getByRole('button', { name: 'Add medicine' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Brand name').fill(name);
    await dialog.getByLabel('SKU').fill(sku);
    await dialog.getByLabel('Class', { exact: true }).selectOption('over_the_counter');
    await dialog.getByLabel('GST rate (%)').fill('12');
    await dialog.getByLabel('Salt', { exact: true }).fill('Paracetamol');
    await dialog.getByLabel('Strength').fill('500 mg');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog).toBeHidden();
}

/** Calls the API as the signed-in user, to set up records whose pages have their own tests. */
export async function call(page: Page, method: string, path: string, body?: unknown) {
    const cookie = (await page.context().cookies()).find(({ name }) => name === 'XSRF-TOKEN');
    const response = await page.request.fetch(`/api/v1${path}`, {
        method,
        headers: {
            Accept: 'application/json',
            'X-XSRF-TOKEN': decodeURIComponent(cookie!.value),
            'Idempotency-Key': crypto.randomUUID(),
        },
        data: body,
    });
    expect(response.ok(), await response.text()).toBe(true);
    const text = await response.text();

    return text ? JSON.parse(text).data : undefined;
}

/** Puts opening stock in the main store: the keeper submits it and the manager approves it. */
export async function addStock(keeper: Page, manager: Page, sku: string, batch: Record<string, unknown>, quantity: number) {
    const [medicine] = await call(keeper, 'GET', `/medicines?search=${sku}`);
    const { id: batch_id } = await call(keeper, 'POST', `/medicines/${medicine.id}/batches`, { batch });
    const [location] = await call(keeper, 'GET', '/locations');
    const { id } = await call(keeper, 'POST', '/inventory/adjustments', {
        kind: 'opening',
        location_id: location.id,
        reason: 'Test stock',
        lines: [{ batch_id, bucket: 'saleable', quantity, unit_cost: '2.5' }],
    });
    await call(manager, 'POST', `/inventory/adjustments/${id}/decision`, { approve: true });
}

/** Adds a medicine counted in tablets, with strips of 10 that carry the barcode `890{sku}`. */
export const createMedicine = (page: Page, sku: string, changes: Record<string, unknown> = {}) =>
    call(page, 'POST', '/medicines', {
        sku,
        name: `Brand ${sku}`,
        generic_name: 'Paracetamol',
        form: 'tablet',
        classification: 'over_the_counter',
        prescription_required: false,
        hsn_code: '3004',
        gst_rate: '12',
        cold_chain: false,
        status: 'active',
        units: [
            { name: 'tablet', quantity: 1, barcode: null, saleable: true },
            { name: 'strip', quantity: 10, barcode: `890${sku}`, saleable: true },
        ],
        composition: [],
        ...changes,
    });

export async function openShift(page: Page, cash: string) {
    await open(page, 'Cash shifts');
    await page.getByRole('button', { name: 'Open shift' }).click();
    await page.getByRole('dialog').getByLabel('Counted cash').fill(cash);
    await page.getByRole('dialog').getByRole('button', { name: 'Open' }).click();
    await expect(page.getByRole('button', { name: 'Close shift' })).toBeVisible();
}

/** The code an authenticator app shows now for a setup key (RFC 6238: SHA-1, 30 seconds, 6 digits). */
export function authenticatorCode(key: string): string {
    const bits = [...key.replace(/[\s=]/g, '')]
        .map((char) => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(char).toString(2).padStart(5, '0'))
        .join('');
    const secret = Buffer.from(bits.match(/.{8}/g)!.map((byte) => parseInt(byte, 2)));
    const counter = Buffer.alloc(8);
    counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000)));
    const hash = createHmac('sha1', secret).update(counter).digest();
    const offset = hash[19]! & 15;

    return String((hash.readUInt32BE(offset) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

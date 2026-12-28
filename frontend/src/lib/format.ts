import type { TenderForm } from './types';

/** `schedule_h1` as `Schedule h1`. */
export const words = (key: string) => (key.charAt(0).toUpperCase() + key.slice(1)).replace(/[_.]/g, ' ');

/** An optional text field: an empty one is sent as null. */
export const optional = (text: string) => text.trim() || null;

const day = new Intl.DateTimeFormat('en-IN', { dateStyle: 'medium', timeZone: 'UTC' });
export const formatDate = (date: string) => day.format(new Date(date));

export const formatTime = (time: string, timeZone: string) =>
    new Intl.DateTimeFormat('en-IN', { dateStyle: 'medium', timeStyle: 'short', timeZone }).format(new Date(time));

const rupees = new Intl.NumberFormat('en-IN', { style: 'currency', currency: 'INR' });
/** Shows an amount the server sent as text. Only for display: the server does all arithmetic. */
export const money = (amount: string | undefined) => (amount === undefined ? '—' : rupees.format(Number(amount)));

export const packName = (unit: { name: string; quantity: number }) =>
    unit.quantity > 1 ? `${unit.name} of ${unit.quantity}` : unit.name;

/** An amount as whole paise, to add and subtract without floating-point errors. NaN when it isn't one. */
export const paise = (amount: string) => (/^\d+(\.\d{1,4})?$/.test(amount.trim()) ? Math.round(Number(amount) * 100) : NaN);
export const rupeesOf = (paise: number) => (paise / 100).toFixed(2);

export const modes = { cash: 'Cash', upi: 'UPI', card: 'Card', bank_transfer: 'Bank transfer', online: 'Online' };

/** A payment as the server takes it. */
export const tenderOf = ({ mode, amount, reference }: TenderForm) => ({
    mode,
    amount: amount.trim(),
    tendered: null,
    reference: mode === 'cash' ? null : optional(reference),
});

/** Shares an amount over documents, oldest first. What is left over is an advance. */
export function settle(amount: string, documents: { id: number; open: string }[]) {
    let left = paise(amount);

    return documents.flatMap(({ id, open }) => {
        const part = Math.min(left, paise(open));
        left -= part;
        return part > 0 ? [{ id, amount: rupeesOf(part) }] : [];
    });
}

/** Today in the pharmacy's time zone, or the day of another moment, as `2026-01-31`. */
export const today = (timeZone: string, time = Date.now()) => new Intl.DateTimeFormat('en-CA', { timeZone }).format(time);

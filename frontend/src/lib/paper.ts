import { useLocalStorage } from '@vueuse/core';
import { computed } from 'vue';
import { paise, rupeesOf } from './format';
import type { Sale } from './types';

/** `height` is missing for a roll, which is as long as what is on it. */
export const papers = {
    '80mm': { label: 'Receipt roll, 80 mm', width: 80, height: undefined },
    '58mm': { label: 'Receipt roll, 58 mm', width: 58, height: undefined },
    a4: { label: 'A4 sheet', width: 210, height: 297 },
    a5: { label: 'A5 sheet, sideways', width: 210, height: 148 },
};
export type Paper = keyof typeof papers;
export const paperOptions = (Object.keys(papers) as Paper[]).map((value) => ({ value, label: papers[value].label }));

/** Belongs to the printer, so each computer remembers its own. */
export function usePaper() {
    const stored = useLocalStorage<string>('paper', '80mm');

    return computed<Paper>({
        get: () => (stored.value in papers ? (stored.value as Paper) : '80mm'),
        set: (paper) => (stored.value = paper),
    });
}

/** Opens the browser's print window. A PDF saved from it gets the title as its name. */
export async function printPaper(title: string) {
    const logos = [...document.querySelectorAll<HTMLImageElement>('.paper img')];
    // One that can't be loaded doesn't stop the printing...
    await Promise.allSettled(logos.map((logo) => logo.decode()));
    const before = document.title;
    document.title = title;
    window.print();
    document.title = before;
}

/** The lines of a sale, or of one of its returns, with what each GST rate comes to. */
export function linesOf(sale: Sale, returnId = 0) {
    const lines = returnId
        ? sale.returns
              .find(({ id }) => id === returnId)!
              .items.map((part) => ({ ...sale.items.find(({ id }) => id === part.sale_item_id)!, ...part, returned: 0 }))
        : sale.items;
    const rates = new Map<string, { taxable: number; tax: number }>();
    for (const line of lines) {
        const sum = rates.get(line.gst_rate) ?? { taxable: 0, tax: 0 };
        rates.set(line.gst_rate, { taxable: sum.taxable + paise(line.taxable), tax: sum.tax + paise(line.tax) });
    }

    return {
        lines,
        rates: [...rates].map(([rate, sum]) => ({ rate, taxable: rupeesOf(sum.taxable), tax: rupeesOf(sum.tax) })),
    };
}

const small =
    'zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen'.split(' ');
const tens = 'twenty thirty forty fifty sixty seventy eighty ninety'.split(' ');

function spell(number: number): string {
    if (number < 20) {
        return small[number]!;
    }
    if (number < 100) {
        return tens[Math.floor(number / 10) - 2]! + (number % 10 ? `-${small[number % 10]}` : '');
    }
    const [size, name] = ([[1e7, 'crore'], [1e5, 'lakh'], [1000, 'thousand'], [100, 'hundred']] as const).find(([size]) => number >= size)!;
    const rest = number % size;

    return `${spell(Math.floor(number / size))} ${name}${rest ? ` ${spell(rest)}` : ''}`;
}

/** `1250.50` as `Rupees one thousand two hundred fifty and fifty paise only`. */
export function inWords(amount: string) {
    const total = paise(amount);
    const part = total % 100;

    return `Rupees ${spell(Math.floor(total / 100))}${part ? ` and ${spell(part)} paise` : ''} only`;
}

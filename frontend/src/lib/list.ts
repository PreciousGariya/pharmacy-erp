import { ref } from 'vue';
import { api } from './api';
import { useRequest } from './request';

interface Page<T> {
    data: T[];
    [next: string]: unknown;
}

/** A list the server sends in pages. `path` gives the address of the first page, with its filters. */
export function useList<T>(path: () => string) {
    const { busy, error, run } = useRequest();
    const items = ref<T[]>();
    const next = ref<string>();

    async function read(address: string): Promise<T[]> {
        const page = await api<Page<T>>('GET', address);
        // The server names the cursor after the parameter that takes it: `next_before` is for `before`...
        const cursor = Object.entries(page).find(([key, value]) => key.startsWith('next_') && value !== null);
        next.value = cursor && `${cursor[0].slice('next_'.length)}=${cursor[1]}`;

        return page.data;
    }

    const load = () =>
        run(async () => {
            items.value = await read(path());
        });
    const more = () =>
        run(async () => {
            const address = path();
            const page = await read(`${address}${address.includes('?') ? '&' : '?'}${next.value}`);
            items.value = [...(items.value as T[]), ...page];
        });

    return { items, next, busy, error, run, load, more };
}

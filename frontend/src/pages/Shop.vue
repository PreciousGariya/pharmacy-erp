<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { money, packName, paise, rupeesOf } from '@/lib/format';
import { useRequest } from '@/lib/request';

interface Pack {
    unit_id: number;
    name: string;
    quantity: number;
    /** Null when there isn’t enough stock. */
    price: string | null;
}

interface Offer {
    medicine_id: number;
    name: string;
    generic_name: string | null;
    form: string;
    manufacturer: string | null;
    needs_prescription: boolean;
    packs: Pack[];
}

interface Window {
    shop: {
        tenant: string;
        branch: string;
        address: string | null;
        phone: string | null;
        drug_licence: string | null;
        notice: string | null;
        hold_hours: number;
        trial: boolean;
    };
    data: Offer[];
    next_offset: number | null;
}

const route = useRoute();
const router = useRouter();
const { busy, error, run } = useRequest();
const shop = ref<Window['shop']>();
const offers = ref<Offer[]>([]);
const next = ref<number | null>(null);
const search = ref('');

const load = (offset = 0) =>
    run(async () => {
        const path = `/shops/${encodeURIComponent(String(route.params.slug))}`;
        const page = await api<Window>('GET', `${path}?offset=${offset}&search=${encodeURIComponent(search.value)}`);
        shop.value = page.shop;
        offers.value = offset ? [...offers.value, ...page.data] : page.data;
        next.value = page.next_offset;
        document.title = page.shop.tenant;
    });
onMounted(() => load());

const basket = ref<{ offer: Offer; pack: Pack; quantity: string | number }[]>([]);
const about = computed(() =>
    basket.value.reduce((sum, line) => sum + paise(line.pack.price ?? '') * Number(line.quantity), 0),
);

function add(offer: Offer, pack: Pack) {
    const same = basket.value.find((line) => line.pack.unit_id === pack.unit_id);
    if (same) {
        same.quantity = Number(same.quantity) + 1;
    } else {
        basket.value.push({ offer, pack, quantity: 1 });
    }
}

const send = useRequest();
const form = reactive({ name: '', phone: '' });
/** Opens the order later, and makes sending it twice harmless. Only the customer has it. */
const token = newKey();

async function order() {
    const body = {
        token,
        name: form.name,
        phone: form.phone,
        items: basket.value.map(({ offer, pack, quantity }) => ({
            medicine_id: offer.medicine_id,
            unit_id: pack.unit_id,
            quantity: Number(quantity),
        })),
    };
    if (await send.run(() => api('POST', `/shops/${encodeURIComponent(String(route.params.slug))}/orders`, body))) {
        await router.push({ path: '/shop-order', hash: `#${token}` });
    }
}
</script>

<template>
    <main class="mx-auto max-w-5xl p-4 md:p-6">
        <header v-if="shop" class="mb-6">
            <h1 class="text-2xl font-semibold">{{ shop.tenant }}</h1>
            <p class="text-sm text-muted-foreground">
                {{ [shop.branch, shop.address].filter(Boolean).join(', ') }}
                <template v-if="shop.phone"> · <a :href="`tel:${shop.phone.replaceAll(' ', '')}`" class="underline underline-offset-4">{{ shop.phone }}</a></template>
                <template v-if="shop.drug_licence"> · Drug licence {{ shop.drug_licence }}</template>
            </p>
            <p v-if="shop.trial" role="note" class="mt-3 rounded-md border border-destructive bg-card p-3 text-sm font-medium">This shop is a trial. Orders aren’t real.</p>
            <p v-if="shop.notice" class="mt-3 text-sm">{{ shop.notice }}</p>
            <p class="mt-3 text-sm">
                Ask for what you need, and collect and pay at the pharmacy. It keeps an accepted order for {{ shop.hold_hours }} hours. For advice, ask the pharmacist.
            </p>
        </header>
        <h1 v-else-if="error" class="mb-4 text-2xl font-semibold">This shop isn’t open</h1>
        <ErrorNote v-if="shop" :message="error" class="mb-4" />
        <p v-if="!shop && busy" role="status">Loading…</p>
        <div v-if="shop" class="grid gap-6 lg:grid-cols-[1fr_20rem]">
            <section aria-labelledby="offers-title">
                <h2 id="offers-title" class="sr-only">Medicines</h2>
                <form class="mb-4 flex items-end gap-2" role="search" @submit.prevent="load()">
                    <FormField v-model="search" class="grow" label="Search" type="search" placeholder="Name or salt" />
                    <Button type="submit" variant="outline" :disabled="busy">Search</Button>
                </form>
                <p v-if="!offers.length" class="rounded-lg border bg-card p-5 text-sm">Nothing found.</p>
                <ul v-else class="divide-y rounded-lg border bg-card">
                    <li v-for="offer in offers" :key="offer.medicine_id" class="p-4">
                        <h3 class="font-medium">
                            {{ offer.name }} <Badge v-if="offer.needs_prescription" variant="outline">Bring your prescription</Badge>
                        </h3>
                        <p class="text-sm text-muted-foreground">{{ [offer.generic_name, offer.form, offer.manufacturer].filter(Boolean).join(', ') }}</p>
                        <ul class="mt-2 grid gap-2">
                            <li v-for="pack in offer.packs" :key="pack.unit_id" class="flex items-center gap-3 text-sm">
                                <span class="grow">{{ packName(pack) }}</span>
                                <template v-if="pack.price">
                                    <span class="tabular-nums">{{ money(pack.price) }}</span>
                                    <Button size="sm" variant="outline" :aria-label="`Add ${packName(pack)} ${offer.name}`" @click="add(offer, pack)">Add</Button>
                                </template>
                                <span v-else class="text-muted-foreground">Not in stock</span>
                            </li>
                        </ul>
                    </li>
                </ul>
                <Button v-if="next" variant="outline" class="mt-4" :disabled="busy" @click="load(next)">Show more</Button>
            </section>
            <form class="grid content-start gap-4 rounded-lg border bg-card p-4" aria-label="Your order" @submit.prevent="order">
                <h2 class="text-lg font-semibold">Your order</h2>
                <p v-if="!basket.length" class="text-sm text-muted-foreground">Nothing yet.</p>
                <template v-else>
                    <div v-for="(line, index) in basket" :key="line.pack.unit_id" class="flex items-end gap-2">
                        <FormField v-model="line.quantity" class="grow" :label="`${line.offer.name}, ${packName(line.pack)}`" type="number" min="1" max="50" required />
                        <Button type="button" variant="ghost" size="sm" :aria-label="`Remove ${packName(line.pack)} ${line.offer.name}`" @click="basket.splice(index, 1)">Remove</Button>
                    </div>
                    <p class="text-sm">About <strong>{{ money(rupeesOf(about)) }}</strong>. You pay the price of the day at the pharmacy.</p>
                    <FormField v-model="form.name" label="Your name" maxlength="255" autocomplete="name" required :errors="send.fields.value.name" />
                    <FormField v-model="form.phone" label="Your phone" type="tel" maxlength="20" autocomplete="tel" required hint="The pharmacy may call you about this order." :errors="send.fields.value.phone" />
                </template>
                <ErrorNote :message="send.error.value" />
                <Button type="submit" size="lg" :disabled="!basket.length || send.busy.value">Send the order</Button>
            </form>
        </div>
    </main>
</template>

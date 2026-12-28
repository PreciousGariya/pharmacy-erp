<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { useRoute } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { formatTime, money, packName } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { OnlineOrder } from '@/lib/types';

type Order = Pick<OnlineOrder, 'number' | 'status' | 'estimate' | 'reason' | 'expires_at'> & {
    items: Omit<OnlineOrder['items'][number], 'medicine_id' | 'unit_id'>[];
    shop: { tenant: string; branch: string; address: string | null; phone: string | null };
};

const token = useRoute().hash.slice(1);
const { busy, error, run } = useRequest();
const order = ref<Order>();
const ask = (action: 'status' | 'cancellation') =>
    run(async () => {
        order.value = (await api<{ data: Order }>('POST', `/shop-orders/${action}`, { token })).data;
    });
const waits = () => order.value?.status === 'placed' || order.value?.status === 'accepted';

let timer = 0;
onMounted(async () => {
    await ask('status');
    timer = window.setInterval(() => waits() && !document.hidden && ask('status'), 60_000);
});
onBeforeUnmount(() => clearInterval(timer));

const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const says: Record<Order['status'], (order: Order) => string> = {
    placed: ({ expires_at }) => `The pharmacy hasn’t answered yet. Nothing is kept for you until it does. It has until ${formatTime(expires_at, zone)}.`,
    accepted: ({ expires_at }) => `It’s ready. Collect and pay by ${formatTime(expires_at, zone)}.`,
    rejected: () => 'The pharmacy can’t fulfil this order.',
    cancelled: () => 'This order is cancelled.',
    collected: () => 'You’ve collected this order. Thank you.',
    expired: () => 'The time for this order is over. You can send a new one.',
};
</script>

<template>
    <main class="mx-auto grid max-w-xl gap-4 p-4 md:p-6">
        <h1 class="text-2xl font-semibold">{{ order ? `Order ${order.number}` : 'Your order' }}</h1>
        <ErrorNote :message="error" />
        <template v-if="order">
            <p role="status" class="rounded-md border border-primary bg-card p-4">{{ says[order.status](order) }}</p>
            <p v-if="order.reason">Reason: {{ order.reason }}</p>
            <section class="rounded-lg border bg-card p-4 text-sm" aria-label="What you asked for">
                <ul class="grid gap-1">
                    <li v-for="(item, index) in order.items" :key="index">
                        {{ item.quantity }} × {{ packName({ name: item.unit_name, quantity: item.unit_quantity }) }} {{ item.medicine }}
                        <strong v-if="item.needs_prescription" class="block font-medium">Bring the original prescription.</strong>
                    </li>
                </ul>
                <p class="mt-3">About {{ money(order.estimate) }}. You pay the price of the day.</p>
            </section>
            <p class="text-sm">
                {{ [order.shop.tenant, order.shop.branch, order.shop.address].filter(Boolean).join(', ') }}
                <template v-if="order.shop.phone"> · <a :href="`tel:${order.shop.phone.replaceAll(' ', '')}`" class="underline underline-offset-4">{{ order.shop.phone }}</a></template>
            </p>
            <div class="flex gap-2">
                <Button v-if="waits()" variant="outline" :disabled="busy" @click="ask('status')">Check again</Button>
                <Button v-if="waits()" variant="ghost" :disabled="busy" @click="ask('cancellation')">Cancel the order</Button>
            </div>
            <p class="text-sm text-muted-foreground">Keep this page’s address to come back. Whoever has it can see and cancel the order.</p>
        </template>
    </main>
</template>

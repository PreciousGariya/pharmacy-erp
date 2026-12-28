<script setup lang="ts">
import { onMounted, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ErrorNote from '@/components/ErrorNote.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { formatTime, money, packName, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { OnlineOrder } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const zone = session.context!.tenant.timezone;
const waiting = ref(true);
const list = useList<OnlineOrder>(() => `/online-orders?waiting=${waiting.value}`);
const { items, next, busy, error } = list;
const answer = useRequest();
onMounted(list.load);

async function accept(order: OnlineOrder) {
    await answer.run(() => api('POST', `/online-orders/${order.id}/decision`, { accept: true, reason: null }));
    // Also after a failure: the order may have ended meanwhile...
    const problem = answer.error.value;
    await list.load();
    answer.error.value = problem;
}

const refusing = ref<OnlineOrder>();
const open = ref(false);
const refusal = useRequest();
const reason = ref('');

function startRefusal(order: OnlineOrder) {
    refusing.value = order;
    reason.value = '';
    refusal.error.value = '';
    open.value = true;
}

async function refuse() {
    const path = `/online-orders/${refusing.value!.id}/decision`;
    if (await refusal.run(() => api('POST', path, { accept: false, reason: reason.value }))) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Online orders" description="Requests from the online shop. Accepting one keeps its stock; the customer pays here." />
    <div class="mb-4 flex max-w-xs items-end gap-2">
        <SelectField
            v-model="waiting"
            class="grow"
            label="Show"
            :options="[
                { value: true, label: 'Open orders' },
                { value: false, label: 'All orders' },
            ]"
            @change="list.load"
        />
        <Button variant="outline" :disabled="busy" @click="list.load">Refresh</Button>
    </div>
    <ErrorNote :message="answer.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="No orders." @more="list.more">
        <ul class="divide-y">
            <li v-for="order in items" :key="order.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ order.number }}, {{ order.name }}
                        <Badge :variant="order.status === 'placed' ? 'default' : 'secondary'">{{ words(order.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        <a :href="`tel:${order.phone.replaceAll(' ', '')}`" class="underline underline-offset-4">{{ order.phone }}</a>, {{ formatTime(order.created_at, zone) }}.
                        About {{ money(order.estimate) }}.
                        <template v-if="order.status === 'placed'">Answer by {{ formatTime(order.expires_at, zone) }}.</template>
                        <template v-else-if="order.status === 'accepted'">Kept until {{ formatTime(order.expires_at, zone) }}.</template>
                        <template v-if="order.reason">Reason: {{ order.reason }}</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="item in order.items" :key="`${item.medicine_id}-${item.unit_id}`">
                            {{ item.quantity }} × {{ packName({ name: item.unit_name, quantity: item.unit_quantity }) }} {{ item.medicine }}<template v-if="item.needs_prescription">, needs a prescription</template>
                        </li>
                    </ul>
                </div>
                <div class="flex items-start gap-2">
                    <Button v-if="order.status === 'placed'" size="sm" :disabled="answer.busy.value" :aria-label="`Accept ${order.number}`" @click="accept(order)">Accept</Button>
                    <Button v-if="order.status === 'accepted'" size="sm" as-child>
                        <RouterLink :to="{ path: '/pos', query: { online: order.id } }">Sell<span class="sr-only"> {{ order.number }}</span></RouterLink>
                    </Button>
                    <Button
                        v-if="order.status === 'placed' || order.status === 'accepted'"
                        size="sm"
                        variant="outline"
                        :aria-label="`Turn down ${order.number}`"
                        @click="startRefusal(order)"
                    >
                        Turn down
                    </Button>
                    <RouterLink v-if="order.sale_id" :to="`/sales/${order.sale_id}`" class="text-sm underline underline-offset-4">Receipt<span class="sr-only"> of {{ order.number }}</span></RouterLink>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="`Turn down ${refusing?.number}`"
        description="Its stock is free again. The customer sees your reason, but gets no message."
        :error="refusal.error.value"
        :busy="refusal.busy.value"
        submit-label="Turn down"
        @submit="refuse"
    >
        <FormField v-model="reason" label="Reason" maxlength="500" required />
    </ModalForm>
</template>

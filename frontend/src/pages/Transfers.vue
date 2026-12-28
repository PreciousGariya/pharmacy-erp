<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { formatTime, optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Bucket, Location, Medicine } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Transfer {
    id: number;
    number: string;
    status: 'requested' | 'approved' | 'rejected' | 'dispatched' | 'closed';
    from_branch_id: number;
    from_branch: string;
    to_branch_id: number;
    to_branch: string;
    notes: string | null;
    close_reason: string | null;
    requested_by: number;
    created_at: string;
    items: { medicine: string; base_unit: string; quantity: number }[];
    lots: { id: number; medicine: string; batch_no: string; quantity: number; received: number }[];
}

const session = useSession();
const here = session.context!.branch_id;
const list = useList<Transfer>(() => '/transfers');
const { items, next, busy, error } = list;
const action = useRequest();
const mayAdjust = session.here('inventory.adjust');
const mayApprove = session.here('inventory.approve');

onMounted(list.load);

async function act(transfer: Transfer, step: string, body?: unknown) {
    await action.run(() => api('POST', `/transfers/${transfer.id}/${step}`, body));
    await list.load();
}

const requesting = ref(false);
const request = useRequest();
const senders = ref<{ id: number; name: string }[]>([]);
const requestForm = reactive({
    from_branch_id: 0,
    notes: '',
    items: [] as { medicine: Medicine; quantity: string }[],
});
let key = '';

async function startRequest() {
    key = newKey();
    Object.assign(requestForm, { from_branch_id: 0, notes: '', items: [] });
    requesting.value = true;
    await request.run(async () => {
        senders.value = (await api<{ data: { id: number; name: string }[] }>('GET', '/transfers/senders')).data;
        requestForm.from_branch_id = senders.value[0]?.id ?? 0;
    });
}

async function submitRequest() {
    const body = {
        from_branch_id: requestForm.from_branch_id,
        notes: optional(requestForm.notes),
        items: requestForm.items.map((item) => ({ medicine_id: item.medicine.id, quantity: Number(item.quantity) })),
    };
    if (await request.run(() => api('POST', '/transfers', body, key))) {
        requesting.value = false;
        await list.load();
    }
}

const receiving = ref(false);
const arrival = useRequest();
const locations = ref<Location[]>([]);
const incoming = ref<Transfer>();
const arrivalForm = reactive({
    location_id: 0,
    lots: [] as { lot_id: number; title: string; quantity: string; max: number; bucket: Bucket }[],
});

async function startArrival(transfer: Transfer) {
    key = newKey();
    incoming.value = transfer;
    arrivalForm.lots = transfer.lots
        .filter((lot) => lot.received < lot.quantity)
        .map((lot) => ({
            lot_id: lot.id,
            title: `${lot.medicine} ${lot.batch_no}`,
            quantity: String(lot.quantity - lot.received),
            max: lot.quantity - lot.received,
            bucket: 'saleable',
        }));
    receiving.value = true;
    await arrival.run(async () => {
        const { data } = await api<{ data: Location[] }>('GET', '/locations');
        locations.value = data.filter((item) => item.status === 'active');
        arrivalForm.location_id = locations.value[0]?.id ?? 0;
    });
}

async function submitArrival() {
    const body = {
        location_id: arrivalForm.location_id,
        lots: arrivalForm.lots
            .filter((lot) => Number(lot.quantity) > 0)
            .map(({ lot_id, quantity, bucket }) => ({ lot_id, quantity: Number(quantity), bucket })),
    };
    if (await arrival.run(() => api('POST', `/transfers/${incoming.value!.id}/receipts`, body, key))) {
        receiving.value = false;
        await list.load();
    }
}

const closing = ref(false);
const shortage = useRequest();
const reason = ref('');

function startClose(transfer: Transfer) {
    incoming.value = transfer;
    reason.value = '';
    shortage.error.value = '';
    closing.value = true;
}

async function submitClose() {
    if (await shortage.run(() => api('POST', `/transfers/${incoming.value!.id}/close`, { reason: reason.value }))) {
        closing.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Transfers" description="Stock between branches. On the way it is in neither.">
        <Button v-if="mayAdjust" @click="startRequest">Ask for stock</Button>
    </PageHeader>
    <ErrorNote :message="action.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="No transfers yet." @more="list.more">
        <ul class="divide-y">
            <li v-for="transfer in items" :key="transfer.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ transfer.number }}: {{ transfer.from_branch }} to {{ transfer.to_branch }}
                        <Badge variant="secondary">{{ words(transfer.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ formatTime(transfer.created_at, session.context!.tenant.timezone) }}<template v-if="transfer.notes">. {{ transfer.notes }}</template>
                        <template v-if="transfer.close_reason">. Closed short: {{ transfer.close_reason }}</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <template v-if="transfer.lots.length">
                            <li v-for="lot in transfer.lots" :key="lot.id">
                                {{ lot.medicine }} {{ lot.batch_no }}: {{ lot.received }} of {{ lot.quantity }} arrived
                            </li>
                        </template>
                        <template v-else>
                            <li v-for="(item, index) in transfer.items" :key="index">
                                {{ item.medicine }}: {{ item.quantity }} {{ item.base_unit }}
                            </li>
                        </template>
                    </ul>
                </div>
                <div class="flex items-start gap-2">
                    <template v-if="transfer.from_branch_id === here">
                        <template v-if="transfer.status === 'requested' && mayApprove">
                            <Button
                                v-if="transfer.requested_by !== session.me!.user.id"
                                size="sm"
                                :disabled="action.busy.value"
                                :aria-label="`Approve ${transfer.number}`"
                                @click="act(transfer, 'decision', { approve: true })"
                            >
                                Approve
                            </Button>
                            <Button
                                size="sm"
                                variant="outline"
                                :disabled="action.busy.value"
                                :aria-label="`Reject ${transfer.number}`"
                                @click="act(transfer, 'decision', { approve: false })"
                            >
                                Reject
                            </Button>
                        </template>
                        <Button
                            v-if="transfer.status === 'approved' && mayAdjust"
                            size="sm"
                            :disabled="action.busy.value"
                            :aria-label="`Send ${transfer.number}`"
                            @click="act(transfer, 'dispatch')"
                        >
                            Send
                        </Button>
                        <Button
                            v-if="transfer.status === 'dispatched' && mayApprove"
                            size="sm"
                            variant="outline"
                            :aria-label="`Close ${transfer.number} short`"
                            @click="startClose(transfer)"
                        >
                            Close short
                        </Button>
                    </template>
                    <Button
                        v-if="transfer.to_branch_id === here && transfer.status === 'dispatched' && mayAdjust"
                        size="sm"
                        :aria-label="`Receive ${transfer.number}`"
                        @click="startArrival(transfer)"
                    >
                        Receive
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="requesting"
        title="Ask for stock"
        description="An approver of the other branch decides."
        :error="request.error.value"
        :busy="request.busy.value"
        submit-label="Send request"
        @submit="submitRequest"
    >
        <SelectField
            v-model="requestForm.from_branch_id"
            label="From branch"
            :options="senders.map(({ id, name }) => ({ value: id, label: name }))"
            :errors="request.fields.value.from_branch_id"
        />
        <MedicinePicker label="Add a medicine" @select="(medicine) => requestForm.items.push({ medicine, quantity: '' })" />
        <div v-for="(item, index) in requestForm.items" :key="item.medicine.id" class="flex items-end gap-2">
            <FormField v-model="item.quantity" class="grow" :label="`${item.medicine.name} (${item.medicine.base_unit})`" type="number" min="1" required />
            <Button type="button" variant="ghost" :aria-label="`Remove ${item.medicine.name}`" @click="requestForm.items.splice(index, 1)">Remove</Button>
        </div>
        <FormField v-model="requestForm.notes" label="Notes" maxlength="500" />
    </ModalForm>

    <ModalForm
        v-model:open="receiving"
        :title="`Receive ${incoming?.number}`"
        description="Enter what arrived. The rest stays on the way."
        :error="arrival.error.value"
        :busy="arrival.busy.value"
        submit-label="Receive"
        @submit="submitArrival"
    >
        <SelectField
            v-model="arrivalForm.location_id"
            label="Store in"
            :options="locations.map((item) => ({ value: item.id, label: `${item.code}: ${item.name}` }))"
        />
        <fieldset v-for="lot in arrivalForm.lots" :key="lot.lot_id" class="grid grid-cols-2 gap-3 rounded-md border p-3">
            <legend class="px-1 text-sm font-medium">{{ lot.title }}</legend>
            <FormField v-model="lot.quantity" label="Arrived" type="number" min="0" :max="lot.max" required />
            <SelectField
                v-model="lot.bucket"
                label="State"
                :options="[
                    { value: 'saleable', label: 'Saleable' },
                    { value: 'quarantine', label: 'Quarantine' },
                    { value: 'damaged', label: 'Damaged' },
                ]"
            />
        </fieldset>
    </ModalForm>

    <ModalForm
        v-model:open="closing"
        :title="`Close ${incoming?.number} short`"
        description="What hasn’t arrived is written off as lost. This can’t be undone."
        :error="shortage.error.value"
        :busy="shortage.busy.value"
        submit-label="Accept the loss"
        @submit="submitClose"
    >
        <FormField v-model="reason" label="Reason" maxlength="500" required />
    </ModalForm>
</template>

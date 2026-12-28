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
import type { Medicine } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Ward {
    id: number;
    name: string;
    status: 'active' | 'inactive';
}

interface WardRequest {
    id: number;
    number: string;
    ward: string;
    status: 'requested' | 'issued' | 'rejected';
    notes: string | null;
    decision_reason: string | null;
    requested_by: number;
    requester: string;
    created_at: string;
    items: { id: number; medicine: string; unit: string; quantity: number }[];
    issued: { id: number; medicine: string; batch_no: string; unit: string; quantity: number; returned: number }[];
}

const session = useSession();
const mayAsk = session.here('ward.request');
const mayIssue = session.here('ward.issue');
const list = useList<WardRequest>(() => '/ward-requests');
const { items, next, busy, error } = list;
const wards = ref<Ward[]>([]);
const wardList = useRequest();
const loadWards = () =>
    wardList.run(async () => {
        wards.value = (await api<{ data: Ward[] }>('GET', '/wards')).data;
    });
onMounted(() => Promise.all([list.load(), loadWards()]));

type Form = 'ask' | 'issue' | 'reject' | 'return' | 'ward';
const form = ref<Form>('ask');
const open = ref(false);
const save = useRequest();
const { fields } = save;
const chosen = ref<WardRequest>();
const editing = ref<Ward>();
const input = reactive({
    ward_id: 0,
    notes: '',
    items: [] as { medicine: Medicine; quantity: string }[],
    lines: [] as { item_id: number; title: string; asked: number; quantity: string | number }[],
    reason: '',
    movement_id: 0,
    quantity: '',
    bucket: 'quarantine' as 'quarantine' | 'damaged',
    name: '',
    status: 'active' as Ward['status'],
});
let key = '';

function start(next: Form, request?: WardRequest, ward?: Ward) {
    key = newKey();
    form.value = next;
    chosen.value = request;
    editing.value = ward;
    save.error.value = '';
    fields.value = {};
    Object.assign(input, {
        ward_id: wards.value.find((item) => item.status === 'active')?.id ?? 0,
        notes: '',
        items: [],
        lines: (request?.items ?? []).map((item) => ({
            item_id: item.id,
            title: `${item.medicine} (${item.unit})`,
            asked: item.quantity,
            quantity: item.quantity,
        })),
        reason: '',
        movement_id: request?.issued.find((item) => item.returned < item.quantity)?.id ?? 0,
        quantity: '',
        bucket: 'quarantine',
        name: ward?.name ?? '',
        status: ward?.status ?? 'active',
    });
    open.value = true;
}

const titles: Record<Form, () => [title: string, description: string, submit: string]> = {
    ask: () => ['Ask for goods', 'For the ward’s own stock. What one patient needs comes with an order.', 'Send request'],
    issue: () => [`Issue ${chosen.value?.number}`, 'First expiry first. Enter 0 for what you don’t issue.', 'Issue'],
    reject: () => [`Reject ${chosen.value?.number}`, 'The ward sees your reason.', 'Reject'],
    return: () => [`Take back from ${chosen.value?.number}`, 'Unused goods can’t be issued again until someone has checked them.', 'Take back'],
    ward: () => [editing.value ? `Edit ${editing.value.name}` : 'Add ward', 'A ward asks this branch for goods.', 'Save'],
};

async function submit() {
    const request = `/ward-requests/${chosen.value?.id}`;
    const decide = (lines: { item_id: number; quantity: number }[]) =>
        api('POST', `${request}/decision`, { lines, reason: optional(input.reason) });
    const actions: Record<Form, () => Promise<unknown>> = {
        ask: () =>
            api(
                'POST',
                '/ward-requests',
                {
                    ward_id: input.ward_id,
                    notes: optional(input.notes),
                    items: input.items.map((item) => ({ medicine_id: item.medicine.id, quantity: Number(item.quantity) })),
                },
                key,
            ),
        issue: () =>
            decide(
                input.lines
                    .map(({ item_id, quantity }) => ({ item_id, quantity: Number(quantity) }))
                    .filter(({ quantity }) => quantity > 0),
            ),
        reject: () => decide([]),
        return: () =>
            api(
                'POST',
                `${request}/returns`,
                { movement_id: input.movement_id, quantity: Number(input.quantity), bucket: input.bucket, reason: input.reason },
                key,
            ),
        ward: () => {
            const body = { name: input.name, status: input.status };
            return editing.value ? api('PUT', `/wards/${editing.value.id}`, body) : api('POST', '/wards', body);
        },
    };
    if (await save.run(actions[form.value])) {
        open.value = false;
        await (form.value === 'ward' ? loadWards() : list.load());
    }
}
</script>

<template>
    <PageHeader title="Wards" description="Goods for the stock of a ward. They leave the branch’s stock as an expense, not a sale.">
        <Button v-if="mayAsk" :disabled="!wards.some((ward) => ward.status === 'active')" @click="start('ask')">Ask for goods</Button>
    </PageHeader>
    <ErrorNote :message="wardList.error.value" class="mb-4" />
    <section v-if="mayIssue" aria-labelledby="wards-title" class="mb-6">
        <h2 id="wards-title" class="mb-2 font-medium">Wards of this branch</h2>
        <ul class="flex flex-wrap items-center gap-2">
            <li v-for="ward in wards" :key="ward.id">
                <Button variant="outline" size="sm" :aria-label="`Edit ${ward.name}`" @click="start('ward', undefined, ward)">
                    {{ ward.name }}<template v-if="ward.status === 'inactive'"> (inactive)</template>
                </Button>
            </li>
            <li><Button variant="ghost" size="sm" @click="start('ward')">Add ward</Button></li>
        </ul>
    </section>
    <ListState :items :busy :error :next empty="No requests yet." @more="list.more">
        <ul class="divide-y">
            <li v-for="request in items" :key="request.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ request.number }}, {{ request.ward }}
                        <Badge :variant="request.status === 'requested' ? 'default' : 'secondary'">{{ words(request.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ request.requester }}, {{ formatTime(request.created_at, session.context!.tenant.timezone) }}<template v-if="request.notes">. {{ request.notes }}</template>
                        <template v-if="request.decision_reason">. Decision: {{ request.decision_reason }}</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="item in request.items" :key="item.id">Asked for {{ item.quantity }} {{ item.unit }} {{ item.medicine }}</li>
                        <li v-for="item in request.issued" :key="`issued-${item.id}`">
                            Issued {{ item.quantity }} {{ item.unit }} {{ item.medicine }}, batch {{ item.batch_no }}<template v-if="item.returned">, {{ item.returned }} came back</template>
                        </li>
                    </ul>
                </div>
                <div v-if="mayIssue" class="flex items-start gap-2">
                    <template v-if="request.status === 'requested' && request.requested_by !== session.me!.user.id">
                        <Button size="sm" :aria-label="`Issue ${request.number}`" @click="start('issue', request)">Issue</Button>
                        <Button size="sm" variant="outline" :aria-label="`Reject ${request.number}`" @click="start('reject', request)">Reject</Button>
                    </template>
                    <Button
                        v-if="request.issued.some((item) => item.returned < item.quantity)"
                        size="sm"
                        variant="outline"
                        :aria-label="`Take back from ${request.number}`"
                        @click="start('return', request)"
                    >
                        Take back
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="titles[form]()[0]"
        :description="titles[form]()[1]"
        :submit-label="titles[form]()[2]"
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <template v-if="form === 'ask'">
            <SelectField
                v-model="input.ward_id"
                label="Ward"
                :options="wards.filter((ward) => ward.status === 'active').map(({ id, name }) => ({ value: id, label: name }))"
                :errors="fields.ward_id"
            />
            <MedicinePicker label="Add a medicine" @select="(medicine) => input.items.push({ medicine, quantity: '' })" />
            <div v-for="(item, index) in input.items" :key="index" class="flex items-end gap-2">
                <FormField v-model="item.quantity" class="grow" :label="`${item.medicine.name} (${item.medicine.base_unit})`" type="number" min="1" required />
                <Button type="button" variant="ghost" :aria-label="`Remove ${item.medicine.name}`" @click="input.items.splice(index, 1)">Remove</Button>
            </div>
            <FormField v-model="input.notes" label="Notes" maxlength="500" hint="Don’t name patients." />
        </template>
        <template v-else-if="form === 'issue'">
            <FormField v-for="line in input.lines" :key="line.item_id" v-model="line.quantity" :label="line.title" type="number" min="0" :max="line.asked" required />
            <FormField v-model="input.reason" label="Note to the ward" maxlength="500" />
        </template>
        <FormField v-else-if="form === 'reject'" v-model="input.reason" label="Reason" maxlength="500" required />
        <template v-else-if="form === 'return'">
            <SelectField
                v-model="input.movement_id"
                label="Goods"
                :options="
                    (chosen?.issued ?? [])
                        .filter((item) => item.returned < item.quantity)
                        .map((item) => ({ value: item.id, label: `${item.medicine} ${item.batch_no}: ${item.quantity - item.returned} ${item.unit}` }))
                "
            />
            <FormField v-model="input.quantity" label="Quantity (base units)" type="number" min="1" required />
            <SelectField
                v-model="input.bucket"
                label="State"
                :options="(['quarantine', 'damaged'] as const).map((value) => ({ value, label: words(value) }))"
            />
            <FormField v-model="input.reason" label="Reason" maxlength="500" required />
        </template>
        <template v-else>
            <FormField v-model="input.name" label="Name" maxlength="100" required :errors="fields.name" />
            <SelectField
                v-model="input.status"
                label="Status"
                :options="(['active', 'inactive'] as const).map((value) => ({ value, label: words(value) }))"
            />
        </template>
    </ModalForm>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import OpeningStockImport from '@/components/OpeningStockImport.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { formatTime, optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Batch, Bucket, Location, Medicine } from '@/lib/types';
import { useSession } from '@/stores/session';

type Kind = 'opening' | 'correction' | 'count' | 'disposal';

interface Adjustment {
    id: number;
    kind: Kind;
    status: 'submitted' | 'approved' | 'rejected';
    reason: string;
    method: string | null;
    witness: string | null;
    certificate: string | null;
    location: string;
    created_by: number;
    created_at: string;
    line_count: number;
    /** The first ones, until someone asks for all. */
    lines: {
        medicine: string;
        base_unit: string;
        batch_no: string;
        bucket: Bucket;
        expected: number | null;
        counted: number | null;
        quantity: number;
    }[];
}

interface Line {
    medicine: Medicine;
    batches: Batch[];
    /** 0 adds a new batch from the fields below. */
    batch_id: number;
    batch_no: string;
    expiry: string;
    mrp: string;
    price_quantity: number;
    bucket: Bucket;
    quantity: string;
    unit_cost: string;
}

const session = useSession();
const list = useList<Adjustment>(() => '/inventory/adjustments');
const { items, next, busy, error } = list;
const decision = useRequest();
const save = useRequest();
const open = ref(false);
const importing = ref(false);
const imported = ref(0);
const locations = ref<Location[]>([]);
const form = reactive({ kind: 'count' as Kind, location_id: 0, reason: '', lines: [] as Line[] });

const kinds = computed(() => [
    ...(session.here('inventory.count') ? [{ value: 'count' as const, label: 'Count: what is on the shelf' }] : []),
    ...(session.here('inventory.adjust')
        ? [
              { value: 'correction' as const, label: 'Correction: add or remove' },
              { value: 'opening' as const, label: 'Opening stock' },
          ]
        : []),
]);

onMounted(list.load);

async function loadLocations() {
    const { data } = await api<{ data: Location[] }>('GET', '/locations');
    locations.value = data.filter((item) => item.status === 'active');
}

async function start() {
    Object.assign(form, { kind: kinds.value[0]!.value, reason: '', lines: [] });
    open.value = true;
    await save.run(async () => {
        await loadLocations();
        form.location_id = locations.value[0]?.id ?? 0;
    });
}

async function startImport() {
    imported.value = 0;
    importing.value = await decision.run(loadLocations);
}

async function afterImport(count: number) {
    imported.value = count;
    await list.load();
}

const showAll = (adjustment: Adjustment) =>
    decision.run(async () => {
        const path = `/inventory/adjustments/${adjustment.id}/lines`;
        adjustment.lines = (await api<{ data: Adjustment['lines'] }>('GET', path)).data;
    });

const addLine = (medicine: Medicine) =>
    save.run(async () => {
        const { data } = await api<{ data: Batch[] }>('GET', `/medicines/${medicine.id}/batches`);
        const pack = medicine.units.filter((unit) => unit.saleable).at(-1)?.quantity ?? 1;
        form.lines.push({
            medicine,
            batches: data,
            batch_id: data[0]?.id ?? 0,
            batch_no: '',
            expiry: '',
            mrp: '',
            price_quantity: pack,
            bucket: 'saleable',
            quantity: '',
            unit_cost: '',
        });
    });

async function submit() {
    const saved = await save.run(async () => {
        for (const line of form.lines) {
            if (!line.batch_id) {
                const { batch_no, expiry, mrp, price_quantity } = line;
                const { data } = await api<{ data: { id: number } }>('POST', `/medicines/${line.medicine.id}/batches`, {
                    batch: { batch_no, expiry, mrp, price_quantity },
                });
                line.batch_id = data.id;
                line.batches.push({ id: data.id, batch_no } as Batch);
            }
        }
        await api('POST', '/inventory/adjustments', {
            kind: form.kind,
            location_id: form.location_id,
            reason: form.reason,
            lines: form.lines.map((line) => ({
                batch_id: line.batch_id,
                bucket: line.bucket,
                quantity: Number(line.quantity),
                unit_cost: optional(line.unit_cost),
            })),
        });
    });
    if (saved) {
        open.value = false;
        await list.load();
    }
}

async function decide(adjustment: Adjustment, approve: boolean) {
    await decision.run(() => api('POST', `/inventory/adjustments/${adjustment.id}/decision`, { approve }));
    await list.load();
}
</script>

<template>
    <PageHeader title="Counts and corrections" description="Stock changes when someone else approves.">
        <Button v-if="session.here('inventory.adjust')" variant="outline" @click="startImport">Import opening stock</Button>
        <Button v-if="kinds.length" @click="start">New</Button>
    </PageHeader>
    <p role="status" class="text-sm" :class="{ 'mb-4': imported }">
        <template v-if="imported">{{ imported }} batches submitted. Someone else must approve them.</template>
    </p>
    <ErrorNote :message="decision.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="Nothing submitted yet." @more="list.more">
        <ul class="divide-y">
            <li v-for="item in items" :key="item.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ words(item.kind) }} {{ item.id }}
                        <Badge :variant="item.status === 'submitted' ? 'default' : 'secondary'">{{ words(item.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ formatTime(item.created_at, session.context!.tenant.timezone) }}, {{ item.location }}. {{ item.reason }}
                        <template v-if="item.method">
                            {{ [item.method, item.witness && `witness ${item.witness}`, item.certificate && `certificate ${item.certificate}`].filter(Boolean).join(', ') }}
                        </template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="(line, index) in item.lines" :key="index">
                            {{ line.medicine }} {{ line.batch_no }}, {{ line.bucket }}:
                            <template v-if="line.counted !== null">counted {{ line.counted }}, expected {{ line.expected }}, </template>
                            <strong>{{ line.quantity > 0 ? '+' : '' }}{{ line.quantity }} {{ line.base_unit }}</strong>
                        </li>
                    </ul>
                    <Button
                        v-if="item.line_count > item.lines.length"
                        variant="outline"
                        size="sm"
                        class="mt-2"
                        :disabled="decision.busy.value"
                        @click="showAll(item)"
                    >
                        Show all {{ item.line_count }} lines<span class="sr-only"> of {{ item.kind }} {{ item.id }}</span>
                    </Button>
                </div>
                <div v-if="item.status === 'submitted' && session.here('inventory.approve')" class="flex items-start gap-2">
                    <Button
                        v-if="item.created_by !== session.me!.user.id"
                        size="sm"
                        :disabled="decision.busy.value"
                        :aria-label="`Approve ${item.kind} ${item.id}`"
                        @click="decide(item, true)"
                    >
                        Approve
                    </Button>
                    <Button
                        size="sm"
                        variant="outline"
                        :disabled="decision.busy.value"
                        :aria-label="`Reject ${item.kind} ${item.id}`"
                        @click="decide(item, false)"
                    >
                        Reject
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <OpeningStockImport v-model:open="importing" :locations @added="afterImport" />
    <ModalForm
        v-model:open="open"
        wide
        title="New count or correction"
        description="Quantities are in base units, such as tablets."
        :error="save.error.value"
        :busy="save.busy.value"
        submit-label="Submit for approval"
        @submit="submit"
    >
        <div class="grid gap-4 sm:grid-cols-2">
            <SelectField v-model="form.kind" label="Kind" :options="kinds" />
            <SelectField
                v-model="form.location_id"
                label="Location"
                :options="locations.map((item) => ({ value: item.id, label: `${item.code}: ${item.name}` }))"
            />
        </div>
        <FormField v-model="form.reason" label="Reason" maxlength="500" required />
        <MedicinePicker label="Add a medicine" @select="addLine" />
        <fieldset v-for="(line, index) in form.lines" :key="index" class="rounded-md border p-3">
            <legend class="px-1 text-sm font-medium">{{ line.medicine.name }}</legend>
            <div class="grid gap-3 sm:grid-cols-3">
                <SelectField
                    v-model="line.batch_id"
                    label="Batch"
                    :options="[...line.batches.map((batch) => ({ value: batch.id, label: batch.batch_no })), { value: 0, label: 'New batch…' }]"
                />
                <template v-if="!line.batch_id">
                    <FormField v-model="line.batch_no" label="Batch number" maxlength="50" required :errors="save.fields.value['batch.batch_no'] ?? save.fields.value.batch_no" />
                    <FormField v-model="line.expiry" label="Expiry as printed" placeholder="08/2027" required :errors="save.fields.value.expiry" />
                    <FormField v-model="line.mrp" label="MRP" inputmode="decimal" required :errors="save.fields.value.mrp" />
                    <SelectField
                        v-model="line.price_quantity"
                        label="MRP is for"
                        :options="line.medicine.units.map((unit) => ({ value: unit.quantity, label: unit.quantity > 1 ? `${unit.name} of ${unit.quantity}` : unit.name }))"
                    />
                </template>
                <SelectField
                    v-model="line.bucket"
                    label="State"
                    :options="[
                        { value: 'saleable', label: 'Saleable' },
                        { value: 'quarantine', label: 'Quarantine' },
                        { value: 'damaged', label: 'Damaged' },
                    ]"
                />
                <FormField
                    v-model="line.quantity"
                    :label="`${form.kind === 'count' ? 'Counted' : 'Quantity'} (${line.medicine.base_unit})`"
                    type="number"
                    :min="form.kind === 'correction' ? undefined : 0"
                    :hint="form.kind === 'correction' ? 'Below zero removes stock.' : undefined"
                    required
                />
                <FormField
                    v-if="form.kind !== 'count'"
                    v-model="line.unit_cost"
                    :label="`Cost per ${line.medicine.base_unit}`"
                    inputmode="decimal"
                    :required="form.kind === 'opening'"
                />
            </div>
            <Button type="button" variant="ghost" size="sm" class="mt-2" @click="form.lines.splice(index, 1)">
                Remove {{ line.medicine.name }}
            </Button>
        </fieldset>
    </ModalForm>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import SupplierSelect from '@/components/SupplierSelect.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { formatTime, money, optional, packName, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Medicine, PurchaseOrder } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const list = useList<PurchaseOrder>(() => '/purchase-orders');
const { items, next, busy, error } = list;
const decision = useRequest();
const save = useRequest();
const open = ref(false);
let key = '';
const form = reactive({
    supplier_id: 0,
    notes: '',
    lines: [] as {
        medicine: Medicine;
        unit_id: number;
        quantity: string;
        unit_price: string;
        discount_percent: string;
        gst_rate: string;
    }[],
});

onMounted(list.load);

function start() {
    key = newKey();
    save.error.value = '';
    Object.assign(form, { supplier_id: 0, notes: '', lines: [] });
    open.value = true;
}

const addLine = (medicine: Medicine) =>
    form.lines.push({
        medicine,
        unit_id: medicine.units.at(-1)!.id,
        quantity: '',
        unit_price: '',
        discount_percent: '',
        gst_rate: medicine.gst_rate ?? '',
    });

async function submit() {
    const body = {
        supplier_id: form.supplier_id,
        notes: optional(form.notes),
        lines: form.lines.map((line) => ({
            medicine_id: line.medicine.id,
            unit_id: line.unit_id,
            quantity: Number(line.quantity),
            unit_price: line.unit_price,
            discount_percent: optional(line.discount_percent),
            gst_rate: optional(line.gst_rate),
        })),
    };
    if (await save.run(() => api('POST', '/purchase-orders', body, key))) {
        open.value = false;
        await list.load();
    }
}

async function decide(order: PurchaseOrder, status: PurchaseOrder['status']) {
    await decision.run(() => api('POST', `/purchase-orders/${order.id}/decision`, { status }));
    await list.load();
}
</script>

<template>
    <PageHeader title="Purchase orders" description="Someone else approves an order before goods can arrive for it.">
        <Button v-if="session.here('purchase.create')" @click="start">New order</Button>
    </PageHeader>
    <ErrorNote :message="decision.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="No orders yet." @more="list.more">
        <ul class="divide-y">
            <li v-for="order in items" :key="order.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ order.number }}, {{ order.supplier }}
                        <Badge :variant="order.status === 'submitted' ? 'default' : 'secondary'">{{ words(order.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ formatTime(order.created_at, session.context!.tenant.timezone) }}<template v-if="order.notes">. {{ order.notes }}</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="line in order.lines" :key="line.id">
                            {{ line.medicine }}: {{ line.quantity }} × {{ packName({ name: line.unit_name, quantity: line.unit_quantity }) }}
                            <template v-if="line.unit_price"> at {{ money(line.unit_price) }}</template>,
                            {{ line.received / line.unit_quantity }} received
                        </li>
                    </ul>
                </div>
                <div v-if="session.here('purchase.approve')" class="flex items-start gap-2">
                    <template v-if="order.status === 'submitted'">
                        <Button
                            v-if="order.created_by !== session.me!.user.id"
                            size="sm"
                            :disabled="decision.busy.value"
                            :aria-label="`Approve ${order.number}`"
                            @click="decide(order, 'approved')"
                        >
                            Approve
                        </Button>
                        <Button size="sm" variant="outline" :disabled="decision.busy.value" :aria-label="`Reject ${order.number}`" @click="decide(order, 'rejected')">
                            Reject
                        </Button>
                    </template>
                    <Button
                        v-else-if="order.status === 'approved'"
                        size="sm"
                        variant="outline"
                        :disabled="decision.busy.value"
                        :aria-label="`Close ${order.number}`"
                        @click="decide(order, 'closed')"
                    >
                        Close
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="open"
        wide
        title="New purchase order"
        description="Prices are for one pack, without GST."
        :error="save.error.value"
        :busy="save.busy.value"
        submit-label="Submit for approval"
        @submit="submit"
    >
        <div class="grid gap-4 sm:grid-cols-2">
            <SupplierSelect v-model="form.supplier_id" :errors="save.fields.value.supplier_id" />
            <FormField v-model="form.notes" label="Notes" maxlength="500" />
        </div>
        <MedicinePicker label="Add a medicine" @select="addLine" />
        <fieldset v-for="(line, index) in form.lines" :key="index" class="rounded-md border p-3">
            <legend class="px-1 text-sm font-medium">{{ line.medicine.name }}</legend>
            <div class="grid gap-3 sm:grid-cols-5">
                <SelectField
                    v-model="line.unit_id"
                    label="Pack"
                    :options="line.medicine.units.map((unit) => ({ value: unit.id, label: packName(unit) }))"
                />
                <FormField v-model="line.quantity" label="Packs" type="number" min="1" required />
                <FormField v-model="line.unit_price" label="Price" inputmode="decimal" required />
                <FormField v-model="line.discount_percent" label="Discount (%)" inputmode="decimal" />
                <FormField v-model="line.gst_rate" label="GST (%)" inputmode="decimal" required />
            </div>
            <Button type="button" variant="ghost" size="sm" class="mt-2" @click="form.lines.splice(index, 1)">
                Remove {{ line.medicine.name }}
            </Button>
        </fieldset>
    </ModalForm>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import DocumentReader from '@/components/DocumentReader.vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicineChoice from '@/components/MedicineChoice.vue';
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
import type { Bucket, GoodsReceipt, Location, Medicine, PurchaseOrder } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Line {
    title: string;
    purchase_order_item_id: number | null;
    medicine: Medicine | null;
    unit_id: number;
    /** The base units in the pack, which the MRP is for. */
    pack: number;
    unit_price: string;
    discount_percent: string;
    gst_rate: string;
    quantity: string;
    free_quantity: string;
    batch_no: string;
    expiry: string;
    mrp: string;
}

/** What the assistant read. Every field may be missing. */
interface Reading {
    supplier_id: number | null;
    supplier_name: string | null;
    supplier_gstin: string | null;
    invoice_no: string | null;
    lines: ReadLine[];
    warnings: string[];
}

interface ReadLine {
    name: string | null;
    pack: string | null;
    quantity: number | null;
    free_quantity: number | null;
    batch_no: string | null;
    expiry: string | null;
    mrp: string | null;
    unit_price: string | null;
    discount_percent: string | null;
    gst_rate: string | null;
    /** The name is the very same as that of the only medicine in the list. */
    same: boolean;
    medicines: Medicine[];
}

const session = useSession();
const list = useList<GoodsReceipt>(() => '/goods-receipts');
const { items, next, busy, error } = list;
const decision = useRequest();
const save = useRequest();
const open = ref(false);
const locations = ref<Location[]>([]);
const orders = ref<PurchaseOrder[]>([]);
let key = '';
const form = reactive({
    purchase_order_id: 0,
    supplier_id: 0,
    location_id: 0,
    delivery_note: '',
    lines: [] as Line[],
});
/** Read from the invoice, and waiting for a person to say which medicine each one is. */
const unclear = ref<ReadLine[]>([]);
const notes = ref<string[]>([]);

function fillIn(reading: Reading) {
    form.supplier_id ||= reading.supplier_id ?? 0;
    form.delivery_note ||= reading.invoice_no ?? '';
    // A second page adds to the first...
    unclear.value.push(...reading.lines.filter((line) => !line.same));
    reading.lines.filter((line) => line.same).forEach((line) => addRead(line, line.medicines[0]!));
    notes.value = [...reading.warnings];
    if (!reading.supplier_id) {
        notes.value.push(`Choose the supplier. The invoice says ${[reading.supplier_name, reading.supplier_gstin].filter(Boolean).join(', ') || 'nothing readable'}.`);
    }
}

/** The pack stays open: a wrong one would multiply the stock and the price. */
const addRead = (line: ReadLine, medicine: Medicine) =>
    form.lines.push({
        title: `${medicine.name}, on the invoice “${[line.name, line.pack].filter(Boolean).join(', ')}”`,
        purchase_order_item_id: null,
        medicine,
        unit_id: 0,
        pack: 0,
        quantity: String(line.quantity ?? ''),
        free_quantity: String(line.free_quantity ?? 0),
        batch_no: line.batch_no ?? '',
        expiry: line.expiry ?? '',
        mrp: line.mrp ?? '',
        unit_price: line.unit_price ?? '',
        discount_percent: line.discount_percent ?? '0',
        gst_rate: line.gst_rate ?? '',
    });
const activeLocations = computed(() =>
    locations.value
        .filter((item) => item.status === 'active')
        .map((item) => ({ value: item.id, label: `${item.code}: ${item.name}` })),
);

onMounted(list.load);

const loadLocations = async () => {
    locations.value = (await api<{ data: Location[] }>('GET', '/locations')).data;
    form.location_id = activeLocations.value[0]?.value ?? 0;
};

async function start() {
    key = newKey();
    Object.assign(form, { purchase_order_id: 0, supplier_id: 0, delivery_note: '', lines: [] });
    unclear.value = [];
    notes.value = [];
    open.value = true;
    await save.run(async () => {
        const [, answer] = await Promise.all([
            loadLocations(),
            api<{ data: PurchaseOrder[] }>('GET', '/purchase-orders?status=approved'),
        ]);
        orders.value = answer.data;
    });
}

const blank = () => ({ quantity: '', free_quantity: '0', batch_no: '', expiry: '', mrp: '', unit_price: '', discount_percent: '0' });

function chooseOrder() {
    unclear.value = [];
    notes.value = [];
    const order = orders.value.find((item) => item.id === form.purchase_order_id);
    form.supplier_id = order?.supplier_id ?? 0;
    form.lines =
        order?.lines
            .filter((line) => line.received < line.quantity * line.unit_quantity)
            .map((line) => ({
                ...blank(),
                title: `${line.medicine}, ${packName({ name: line.unit_name, quantity: line.unit_quantity })}`,
                purchase_order_item_id: line.id,
                medicine: null,
                unit_id: 0,
                pack: line.unit_quantity,
                gst_rate: line.gst_rate,
                quantity: String(line.quantity - line.received / line.unit_quantity),
            })) ?? [];
}

const addLine = (medicine: Medicine) => {
    const unit = medicine.units.filter((item) => item.saleable).at(-1) ?? medicine.units[0]!;
    form.lines.push({
        ...blank(),
        title: medicine.name,
        purchase_order_item_id: null,
        medicine,
        unit_id: unit.id,
        pack: unit.quantity,
        gst_rate: medicine.gst_rate ?? '',
    });
};

async function submit() {
    if (unclear.value.length || form.lines.some((line) => line.medicine && !line.unit_id)) {
        save.error.value = 'Choose the medicine and the pack of every line, or leave the line out.';
        return;
    }
    const body = {
        supplier_id: form.supplier_id,
        purchase_order_id: form.purchase_order_id || null,
        location_id: form.location_id,
        delivery_note: optional(form.delivery_note),
        lines: form.lines.map((line) => ({
            purchase_order_item_id: line.purchase_order_item_id,
            medicine_id: line.medicine?.id ?? null,
            unit_id: line.unit_id || null,
            unit_price: optional(line.unit_price),
            // An order's line keeps its own discount...
            discount_percent: line.medicine ? optional(line.discount_percent) : null,
            gst_rate: optional(line.gst_rate),
            quantity: Number(line.quantity),
            free_quantity: Number(line.free_quantity),
            batch: {
                batch_no: line.batch_no,
                expiry: line.expiry,
                mrp: line.mrp,
                price_quantity: line.medicine?.units.find((unit) => unit.id === line.unit_id)?.quantity ?? line.pack,
            },
        })),
    };
    if (await save.run(() => api('POST', '/goods-receipts', body, key))) {
        open.value = false;
        await list.load();
    }
}

async function decide(receipt: GoodsReceipt, post: boolean) {
    await decision.run(() => api('POST', `/goods-receipts/${receipt.id}/decision`, { post }));
    await list.load();
}

const returning = ref(false);
const sendBack = useRequest();
const source = ref<GoodsReceipt>();
const returnForm = reactive({ item_id: 0, location_id: 0, bucket: 'saleable' as Bucket, quantity: '', reason: '' });
let returnKey = '';

async function startReturn(receipt: GoodsReceipt) {
    returnKey = newKey();
    source.value = receipt;
    Object.assign(returnForm, { item_id: receipt.lines[0]!.id, bucket: 'saleable', quantity: '', reason: '' });
    returning.value = true;
    await sendBack.run(async () => {
        await loadLocations();
        returnForm.location_id = form.location_id;
    });
}

async function submitReturn() {
    const { item_id, location_id, bucket, quantity, reason } = returnForm;
    const body = {
        goods_receipt_id: source.value!.id,
        reason,
        lines: [{ goods_receipt_item_id: item_id, location_id, bucket, quantity: Number(quantity) }],
    };
    if (await sendBack.run(() => api('POST', '/purchase-returns', body, returnKey))) {
        returning.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Goods received" description="Goods are in stock once their receipt is posted.">
        <Button v-if="session.here('purchase.post')" @click="start">New receipt</Button>
    </PageHeader>
    <ErrorNote :message="decision.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="Nothing received yet." @more="list.more">
        <ul class="divide-y">
            <li v-for="receipt in items" :key="receipt.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ receipt.number }}, {{ receipt.supplier }}
                        <Badge :variant="receipt.status === 'draft' ? 'default' : 'secondary'">{{ words(receipt.status) }}</Badge>
                        <Badge v-if="receipt.purchase_invoice_id" variant="outline" class="ml-1">Invoiced</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ formatTime(receipt.created_at, session.context!.tenant.timezone) }}<template v-if="receipt.order_number">, for {{ receipt.order_number }}</template>
                        <template v-if="receipt.taxable">, {{ money(receipt.taxable) }} + {{ money(receipt.tax) }} GST</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="line in receipt.lines" :key="line.id">
                            {{ line.medicine }} {{ line.batch_no }}: {{ line.quantity }}
                            <template v-if="line.free_quantity">+ {{ line.free_quantity }} free</template>
                            × {{ packName({ name: line.unit_name, quantity: line.unit_quantity }) }}
                            <template v-if="line.returned">, {{ line.returned }} {{ line.base_unit }} sent back</template>
                        </li>
                    </ul>
                </div>
                <div class="flex items-start gap-2">
                    <template v-if="receipt.status === 'draft' && session.here('purchase.post')">
                        <Button size="sm" :disabled="decision.busy.value" :aria-label="`Post ${receipt.number}`" @click="decide(receipt, true)">Post</Button>
                        <Button size="sm" variant="outline" :disabled="decision.busy.value" :aria-label="`Cancel ${receipt.number}`" @click="decide(receipt, false)">
                            Cancel
                        </Button>
                    </template>
                    <Button
                        v-if="receipt.status === 'posted' && session.here('purchase.approve') && session.here('inventory.view')"
                        size="sm"
                        variant="outline"
                        :aria-label="`Send back goods of ${receipt.number}`"
                        @click="startReturn(receipt)"
                    >
                        Send back
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="open"
        wide
        title="New goods receipt"
        description="It is saved as a draft. Check it against the delivery, then post it."
        :error="save.error.value"
        :busy="save.busy.value"
        submit-label="Save draft"
        @submit="submit"
    >
        <DocumentReader v-if="!form.purchase_order_id" job="invoices" path="invoice-readings" label="Fill in from the supplier’s invoice" @read="fillIn" />
        <div v-if="notes.length" role="status" class="rounded-md border border-primary py-2 pl-8 pr-3 text-sm">
            <ul class="list-disc">
                <li v-for="note in notes" :key="note">{{ note }}</li>
            </ul>
        </div>
        <div class="grid gap-4 sm:grid-cols-2">
            <SelectField
                v-model="form.purchase_order_id"
                label="Order"
                :options="[{ value: 0, label: 'Without an order' }, ...orders.map((order) => ({ value: order.id, label: `${order.number}, ${order.supplier}` }))]"
                @change="chooseOrder"
            />
            <SupplierSelect v-if="!form.purchase_order_id" v-model="form.supplier_id" :errors="save.fields.value.supplier_id" />
            <SelectField v-model="form.location_id" label="Store in" :options="activeLocations" />
            <FormField v-model="form.delivery_note" label="Delivery note" maxlength="100" />
        </div>
        <MedicineChoice
            v-for="(line, index) in unclear"
            :key="`${index}-${line.name}`"
            :written="[line.name, line.pack].filter(Boolean).join(', ') || 'something unreadable'"
            :suggestions="line.medicines"
            @choose="(medicine) => addRead(unclear.splice(index, 1)[0]!, medicine)"
            @skip="unclear.splice(index, 1)"
        />
        <MedicinePicker v-if="!form.purchase_order_id" label="Add a medicine" @select="addLine" />
        <fieldset v-for="(line, index) in form.lines" :key="index" class="rounded-md border p-3">
            <legend class="px-1 text-sm font-medium">{{ line.title }}</legend>
            <div class="grid gap-3 sm:grid-cols-4">
                <template v-if="line.medicine">
                    <SelectField
                        v-model="line.unit_id"
                        label="Pack"
                        :options="[...(line.unit_id ? [] : [{ value: 0, label: 'Choose…' }]), ...line.medicine.units.map((unit) => ({ value: unit.id, label: packName(unit) }))]"
                    />
                    <FormField v-model="line.unit_price" label="Price without GST" inputmode="decimal" required />
                    <FormField v-model="line.discount_percent" label="Discount (%)" inputmode="decimal" required />
                    <FormField v-model="line.gst_rate" label="GST (%)" inputmode="decimal" required />
                </template>
                <FormField v-model="line.quantity" label="Packs paid" type="number" min="0" required />
                <FormField v-model="line.free_quantity" label="Packs free" type="number" min="0" required />
                <FormField v-model="line.batch_no" label="Batch number" maxlength="50" required />
                <FormField v-model="line.expiry" label="Expiry as printed" placeholder="08/2027" required />
                <FormField v-model="line.mrp" label="MRP per pack" inputmode="decimal" required />
            </div>
            <Button type="button" variant="ghost" size="sm" class="mt-2" @click="form.lines.splice(index, 1)">
                Remove {{ line.title }}
            </Button>
        </fieldset>
    </ModalForm>

    <ModalForm
        v-model:open="returning"
        title="Send goods back"
        :description="`${source?.number}, ${source?.supplier}. The supplier owes you what the receipt charged for them.`"
        :error="sendBack.error.value"
        :busy="sendBack.busy.value"
        submit-label="Send back"
        @submit="submitReturn"
    >
        <SelectField
            v-model="returnForm.item_id"
            label="Goods"
            :options="source?.lines.map((line) => ({ value: line.id, label: `${line.medicine} ${line.batch_no}` })) ?? []"
        />
        <SelectField v-model="returnForm.location_id" label="From location" :options="activeLocations" />
        <SelectField
            v-model="returnForm.bucket"
            label="State"
            :options="[
                { value: 'saleable', label: 'Saleable' },
                { value: 'quarantine', label: 'Quarantine' },
                { value: 'damaged', label: 'Damaged' },
            ]"
        />
        <FormField v-model="returnForm.quantity" label="Quantity (base units)" type="number" min="1" required />
        <FormField v-model="returnForm.reason" label="Reason" maxlength="500" required />
    </ModalForm>
</template>

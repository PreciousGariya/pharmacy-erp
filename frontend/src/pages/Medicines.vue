<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import MedicineImport from '@/components/MedicineImport.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { optional, packName, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Classification, Medicine } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const search = ref('');
const list = useList<Medicine>(() => `/medicines?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
const save = useRequest();
const { fields } = save;
const open = ref(false);
const editing = ref<Medicine>();
const importing = ref(false);
const added = ref(0);

const blank = () => ({
    sku: '',
    name: '',
    generic_name: '',
    form: 'tablet',
    manufacturer: '',
    classification: 'unclassified' as Classification,
    prescription_required: false,
    hsn_code: '',
    gst_rate: '',
    cold_chain: false,
    reorder_level: '',
    status: 'active' as Medicine['status'],
    units: [
        { name: 'tablet', quantity: '1', barcode: '', saleable: true },
        { name: 'strip', quantity: '10', barcode: '', saleable: true },
    ],
    composition: [{ salt: '', strength: '' }],
});
const form = reactive(blank());

const classes = (['unclassified', 'over_the_counter', 'schedule_h', 'schedule_h1', 'schedule_x'] as const).map(
    (value) => ({ value, label: value === 'unclassified' ? 'Unclassified: can’t be sold' : words(value) }),
);

onMounted(list.load);

function edit(medicine?: Medicine) {
    editing.value = medicine;
    save.error.value = '';
    fields.value = {};
    Object.assign(
        form,
        blank(),
        medicine && {
            sku: medicine.sku,
            name: medicine.name,
            generic_name: medicine.generic_name ?? '',
            form: medicine.form,
            manufacturer: medicine.manufacturer ?? '',
            classification: medicine.classification,
            prescription_required: medicine.prescription_required,
            hsn_code: medicine.hsn_code ?? '',
            gst_rate: medicine.gst_rate ?? '',
            cold_chain: medicine.cold_chain,
            reorder_level: medicine.reorder_level?.toString() ?? '',
            status: medicine.status,
            units: medicine.units.map((unit) => ({
                name: unit.name,
                quantity: String(unit.quantity),
                barcode: unit.barcode ?? '',
                saleable: unit.saleable,
            })),
            composition: medicine.composition.map((part) => ({ ...part })),
        },
    );
    open.value = true;
}

const pricing = ref<Medicine>();
const priceOpen = ref(false);
const price = useRequest();
const prices = ref<{ min_quantity: string | number; price: string; price_quantity: string | number }[]>([]);

function addPrice() {
    const pack = pricing.value!.units.at(-1)!.quantity;
    prices.value.push({ min_quantity: pack, price: '', price_quantity: pack });
}

async function startPrices(medicine: Medicine) {
    pricing.value = medicine;
    prices.value = [];
    const loaded = await price.run(async () => {
        prices.value = (
            await api<{ data: typeof prices.value }>('GET', `/medicines/${medicine.id}/wholesale-prices`)
        ).data;
    });
    // Saving a list that failed to load would delete the prices...
    if (loaded) {
        priceOpen.value = true;
    }
}

async function submitPrices() {
    const body = {
        prices: prices.value.map((item) => ({
            min_quantity: Number(item.min_quantity),
            price: item.price,
            price_quantity: Number(item.price_quantity),
        })),
    };
    if (await price.run(() => api('PUT', `/medicines/${pricing.value!.id}/wholesale-prices`, body))) {
        priceOpen.value = false;
    }
}

async function submit() {
    const body = {
        ...form,
        generic_name: optional(form.generic_name),
        manufacturer: optional(form.manufacturer),
        hsn_code: optional(form.hsn_code),
        gst_rate: optional(String(form.gst_rate)),
        reorder_level: String(form.reorder_level).trim() ? Number(form.reorder_level) : null,
        units: form.units.map((unit) => ({
            ...unit,
            quantity: Number(unit.quantity),
            barcode: optional(unit.barcode),
        })),
        composition: form.composition.filter((part) => part.salt.trim()),
    };
    const saved = await save.run(() =>
        editing.value ? api('PUT', `/medicines/${editing.value.id}`, body) : api('POST', '/medicines', body),
    );
    if (saved) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Medicines" description="What each product is. Its stock and prices belong to its batches.">
        <template v-if="session.here('medicines.create')">
            <Button variant="outline" @click="importing = true">Import</Button>
            <Button @click="edit()">Add medicine</Button>
        </template>
    </PageHeader>
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Name, salt, SKU or barcode" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <p role="status" :class="{ 'mb-4 text-sm': added }">
        <template v-if="added">{{ added }} medicines added.</template>
    </p>
    <ErrorNote v-if="!priceOpen" :message="price.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="No medicines found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Name</TableHead>
                    <TableHead>Composition</TableHead>
                    <TableHead>Packs</TableHead>
                    <TableHead>Class</TableHead>
                    <TableHead>GST</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="medicine in items" :key="medicine.id">
                    <TableCell>
                        <span class="font-medium">{{ medicine.name }}</span>
                        <Badge v-if="medicine.status === 'discontinued'" variant="outline" class="ml-2">
                            Discontinued
                        </Badge>
                        <div class="text-xs text-muted-foreground">
                            {{ medicine.sku }}<template v-if="medicine.manufacturer"> · {{ medicine.manufacturer }}</template>
                        </div>
                    </TableCell>
                    <TableCell class="whitespace-normal">
                        {{ medicine.composition.map((part) => `${part.salt} ${part.strength}`).join(' + ') || '—' }}
                    </TableCell>
                    <TableCell>
                        {{ medicine.units.map(packName).join(', ') }}
                    </TableCell>
                    <TableCell>
                        <Badge :variant="medicine.classification === 'unclassified' ? 'destructive' : 'secondary'">
                            {{ words(medicine.classification) }}
                        </Badge>
                        <span v-if="medicine.prescription_required" class="ml-1 text-xs">Rx</span>
                    </TableCell>
                    <TableCell>{{ medicine.gst_rate ? `${medicine.gst_rate}%` : 'Not set' }}</TableCell>
                    <TableCell class="space-x-2 text-right">
                        <Button
                            v-if="session.here('medicines.update')"
                            variant="ghost"
                            size="sm"
                            :aria-label="`Wholesale prices of ${medicine.name}`"
                            @click="startPrices(medicine)"
                        >
                            Wholesale
                        </Button>
                        <Button
                            v-if="session.here('medicines.update')"
                            variant="outline"
                            size="sm"
                            :aria-label="`Edit ${medicine.name}`"
                            @click="edit(medicine)"
                        >
                            Edit
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        wide
        :title="editing ? `Edit ${editing.name}` : 'Add medicine'"
        description="A pharmacist must set the class before the medicine can be sold."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.name" label="Brand name" maxlength="255" required :errors="fields.name" />
            <FormField v-model="form.sku" label="SKU" maxlength="50" required :errors="fields.sku" />
            <FormField v-model="form.generic_name" label="Generic name" maxlength="255" :errors="fields.generic_name" />
            <FormField v-model="form.manufacturer" label="Manufacturer" maxlength="255" :errors="fields.manufacturer" />
            <FormField v-model="form.form" label="Form" maxlength="50" required :errors="fields.form" />
            <SelectField
                v-model="form.classification"
                label="Class"
                :options="classes"
                :errors="fields.classification"
            />
            <FormField v-model="form.hsn_code" label="HSN code" inputmode="numeric" :errors="fields.hsn_code" />
            <FormField
                v-model="form.gst_rate"
                label="GST rate (%)"
                inputmode="decimal"
                hint="Needed before it can be sold."
                :errors="fields.gst_rate"
            />
            <FormField
                v-model="form.reorder_level"
                label="Reorder level (base units)"
                type="number"
                min="0"
                :errors="fields.reorder_level"
            />
            <SelectField
                v-model="form.status"
                label="Status"
                :options="[
                    { value: 'active', label: 'Active' },
                    { value: 'discontinued', label: 'Discontinued' },
                ]"
            />
            <label class="flex items-center gap-2 text-sm">
                <input v-model="form.prescription_required" type="checkbox" class="accent-primary" /> Needs a prescription
            </label>
            <label class="flex items-center gap-2 text-sm">
                <input v-model="form.cold_chain" type="checkbox" class="accent-primary" /> Keep refrigerated
            </label>
        </div>
        <p v-if="fields.prescription_required" class="text-sm text-destructive">{{ fields.prescription_required[0] }}</p>

        <fieldset class="grid gap-2">
            <legend class="mb-1 text-sm font-medium">Units: the one that holds 1 is what stock is counted in</legend>
            <div v-for="(unit, index) in form.units" :key="index" class="flex flex-wrap items-end gap-2">
                <FormField v-model="unit.name" class="w-28" label="Unit" maxlength="50" required />
                <FormField v-model="unit.quantity" class="w-24" label="Holds" type="number" min="1" required />
                <FormField v-model="unit.barcode" class="w-40" label="Barcode" maxlength="64" />
                <label class="flex h-9 items-center gap-2 text-sm">
                    <input v-model="unit.saleable" type="checkbox" class="accent-primary" /> Sold
                </label>
                <Button type="button" variant="ghost" :aria-label="`Remove unit ${unit.name}`" @click="form.units.splice(index, 1)">
                    Remove
                </Button>
            </div>
            <Button
                type="button"
                variant="outline"
                size="sm"
                class="justify-self-start"
                @click="form.units.push({ name: '', quantity: '', barcode: '', saleable: true })"
            >
                Add unit
            </Button>
        </fieldset>

        <fieldset class="grid gap-2">
            <legend class="mb-1 text-sm font-medium">Composition</legend>
            <div v-for="(part, index) in form.composition" :key="index" class="flex flex-wrap items-end gap-2">
                <FormField v-model="part.salt" class="w-56" label="Salt" maxlength="255" />
                <FormField v-model="part.strength" class="w-32" label="Strength" maxlength="50" :required="!!part.salt" />
                <Button type="button" variant="ghost" :aria-label="`Remove salt ${part.salt}`" @click="form.composition.splice(index, 1)">
                    Remove
                </Button>
            </div>
            <Button
                type="button"
                variant="outline"
                size="sm"
                class="justify-self-start"
                @click="form.composition.push({ salt: '', strength: '' })"
            >
                Add salt
            </Button>
        </fieldset>
    </ModalForm>

    <ModalForm
        v-model:open="priceOpen"
        :title="`Wholesale prices of ${pricing?.name}`"
        description="With GST, and never above the MRP. Without a price it isn’t sold wholesale."
        :error="price.error.value"
        :busy="price.busy.value"
        @submit="submitPrices"
    >
        <fieldset v-for="(item, index) in prices" :key="index" class="grid grid-cols-3 gap-3 rounded-md border p-3">
            <legend class="px-1 text-sm font-medium">Price {{ index + 1 }}</legend>
            <FormField v-model="item.min_quantity" :label="`From (${pricing?.base_unit})`" type="number" min="1" required />
            <FormField v-model="item.price" label="Price" inputmode="decimal" required />
            <FormField v-model="item.price_quantity" :label="`For (${pricing?.base_unit})`" type="number" min="1" required />
            <Button type="button" variant="ghost" size="sm" class="justify-self-start" @click="prices.splice(index, 1)">Remove price {{ index + 1 }}</Button>
        </fieldset>
        <Button type="button" variant="outline" size="sm" class="justify-self-start" @click="addPrice">Add price</Button>
    </ModalForm>

    <MedicineImport
        v-model:open="importing"
        @added="
            (count) => {
                added = count;
                list.load();
            }
        "
    />
</template>

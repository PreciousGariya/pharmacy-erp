<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import FileImport, { type Preview } from '@/components/FileImport.vue';
import SelectField from '@/components/SelectField.vue';
import { TableCell } from '@/components/ui/table';
import { money, packName, words } from '@/lib/format';
import type { Location } from '@/lib/types';

const props = defineProps<{ locations: Location[] }>();
const open = defineModel<boolean>('open', { required: true });
defineEmits<{ added: [count: number] }>();

interface Stock extends Preview {
    value: string;
    expired: number;
    sample: {
        medicine: string;
        pack: string;
        pack_quantity: number;
        batch_no: string;
        expiry: string;
        mrp: string;
        quantity: number;
        bucket: string;
    }[];
}
const stock = (preview: Preview) => preview as Stock;
const line = (item: object) => item as Stock['sample'][number];

const location = ref(0);
watch(
    () => props.locations,
    (all) => (location.value = all[0]?.id ?? 0),
    { immediate: true },
);
const query = computed(() => `?location_id=${location.value}`);
</script>

<template>
    <FileImport
        v-model:open="open"
        title="Import opening stock"
        description="For the stock you had before this system. It counts once someone else approves it."
        of="batches"
        verb="Submit"
        template="/opening-stock-template.csv"
        :preview-path="`/inventory/opening-stock/import-preview${query}`"
        :path="`/inventory/opening-stock/imports${query}`"
        :columns="['Medicine', 'Batch', 'Expiry', 'MRP', 'Quantity', 'State']"
        @added="$emit('added', $event)"
    >
        <SelectField
            v-model="location"
            label="Location"
            :options="locations.map((item) => ({ value: item.id, label: `${item.code}: ${item.name}` }))"
        />
        <template #help>
            One batch per line, for medicines you already added. Quantity, cost, MRP and price are all for the pack you
            name, such as a strip. Loose is what is left of an opened pack. The cost is without GST.
        </template>
        <template #summary="{ preview }">
            They cost {{ money(stock(preview).value) }} together.
            <template v-if="stock(preview).expired">
                {{ stock(preview).expired }} already expired and can’t be sold.
            </template>
        </template>
        <template #row="{ item }">
            <TableCell class="whitespace-normal">{{ line(item).medicine }}</TableCell>
            <TableCell>{{ line(item).batch_no }}</TableCell>
            <TableCell>{{ line(item).expiry }}</TableCell>
            <TableCell>
                {{ money(line(item).mrp) }} per {{ packName({ name: line(item).pack, quantity: line(item).pack_quantity }) }}
            </TableCell>
            <TableCell>{{ line(item).quantity }}</TableCell>
            <TableCell>{{ words(line(item).bucket) }}</TableCell>
        </template>
    </FileImport>
</template>

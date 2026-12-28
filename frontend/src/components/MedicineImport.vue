<script setup lang="ts">
import FileImport, { type Preview } from '@/components/FileImport.vue';
import { TableCell } from '@/components/ui/table';
import { packName, words } from '@/lib/format';
import type { Medicine } from '@/lib/types';

const open = defineModel<boolean>('open', { required: true });
defineEmits<{ added: [count: number] }>();

interface Medicines extends Preview {
    unclassified: number;
    sample: Pick<Medicine, 'sku' | 'name' | 'classification' | 'units'>[];
}
const summary = (preview: Preview) => (preview as Medicines).unclassified;
const medicine = (item: object) => item as Medicines['sample'][number];
</script>

<template>
    <FileImport
        v-model:open="open"
        title="Import medicines"
        description="Adds new medicines from a CSV file. It never changes the ones you have."
        of="medicines"
        verb="Add"
        template="/medicine-import-template.csv"
        preview-path="/medicines/import-preview"
        path="/medicines/imports"
        :columns="['SKU', 'Name', 'Packs', 'Class']"
        @added="$emit('added', $event)"
    >
        <template #help>One medicine per line. Each pack says how many base units it holds.</template>
        <template #summary="{ preview }">
            <template v-if="summary(preview)">
                {{ summary(preview) }} without a class can’t be sold until a pharmacist sets it.
            </template>
        </template>
        <template #row="{ item }">
            <TableCell>{{ medicine(item).sku }}</TableCell>
            <TableCell class="whitespace-normal">{{ medicine(item).name }}</TableCell>
            <TableCell>{{ medicine(item).units.map(packName).join(', ') }}</TableCell>
            <TableCell>{{ words(medicine(item).classification) }}</TableCell>
        </template>
    </FileImport>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue';
import SelectField from '@/components/SelectField.vue';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import type { Supplier } from '@/lib/types';

defineProps<{ errors?: string[] }>();
const model = defineModel<number>({ required: true });
const { error, run } = useRequest();
const suppliers = ref<Supplier[]>([]);

// shortcut: offers the first 50 suppliers by name, make it a search when a pharmacy has more...
onMounted(() =>
    run(async () => {
        const { data } = await api<{ data: Supplier[] }>('GET', '/suppliers');
        suppliers.value = data.filter((supplier) => supplier.status === 'active');
    }),
);
</script>

<template>
    <SelectField
        v-model="model"
        label="Supplier"
        :options="[{ value: 0, label: 'Choose…' }, ...suppliers.map(({ id, name }) => ({ value: id, label: name }))]"
        :errors="error ? [error] : errors"
    />
</template>

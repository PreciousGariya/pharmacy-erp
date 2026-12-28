<script setup lang="ts">
import { ref, watch } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import type { Medicine, Unit } from '@/lib/types';

defineProps<{ label?: string }>();
const emit = defineEmits<{ select: [medicine: Medicine, scanned?: Unit] }>();
const { error, run } = useRequest();
const search = ref('');
const found = ref<Medicine[]>();
let timer = 0;
let latest = 0;

watch(search, (term) => {
    clearTimeout(timer);
    found.value = undefined;
    if (term.trim().length > 1) {
        timer = window.setTimeout(() => find(term), 200);
    }
});

/** Shows the answer to the newest search only, whatever order the answers arrive in. */
async function find(term: string) {
    const ticket = ++latest;
    const { data } = await api<{ data: Medicine[] }>(
        'GET',
        `/medicines?status=active&search=${encodeURIComponent(term)}`,
    ).catch(async (reason) => {
        await run(() => Promise.reject(reason));
        return { data: [] };
    });
    if (ticket === latest && search.value === term) {
        found.value = data.slice(0, 8);
    }
}

function choose(medicine: Medicine) {
    const code = search.value.trim();
    search.value = '';
    emit('select', medicine, medicine.units.find((unit) => unit.barcode === code));
}

/** A scanner types faster than the search starts and ends with Enter, so this searches at once. */
async function enter() {
    if (!found.value) {
        clearTimeout(timer);
        await find(search.value);
        if (found.value && (found.value as Medicine[]).length !== 1) {
            return;
        }
    }
    if (found.value?.[0]) {
        choose(found.value[0]);
    }
}
</script>

<template>
    <div class="grid gap-2">
        <FormField
            v-model="search"
            :label="label ?? 'Find a medicine'"
            type="search"
            autocomplete="off"
            hint="Name, salt, SKU or barcode."
            @keydown.enter.prevent="search.trim() && enter()"
        />
        <ErrorNote :message="error" />
        <ul v-if="found" class="divide-y rounded-md border bg-card" aria-label="Medicines found">
            <li v-for="medicine in found" :key="medicine.id">
                <button type="button" class="w-full px-3 py-2 text-left text-sm hover:bg-accent" @click="choose(medicine)">
                    <strong class="font-medium">{{ medicine.name }}</strong>
                    <span class="text-muted-foreground"> {{ medicine.generic_name }} {{ medicine.sku }}</span>
                </button>
            </li>
            <li v-if="!found.length" class="px-3 py-2 text-sm">Nothing found.</li>
        </ul>
    </div>
</template>

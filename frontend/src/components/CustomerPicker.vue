<script setup lang="ts">
import { ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { money } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Customer } from '@/lib/types';

const model = defineModel<Customer>();
const { busy, error, run } = useRequest();
const search = ref('');
const found = ref<Customer[]>();

const find = () =>
    run(async () => {
        const { data } = await api<{ data: Customer[] }>('GET', `/customers?search=${encodeURIComponent(search.value)}`);
        found.value = data.filter((customer) => customer.status === 'active').slice(0, 8);
    });

function choose(customer: Customer) {
    model.value = customer;
    found.value = undefined;
    search.value = '';
}
</script>

<template>
    <div v-if="model" class="flex items-center gap-2 rounded-md border p-3 text-sm">
        <p class="grow">
            <strong class="font-medium">{{ model.name }}</strong>
            <span class="block text-muted-foreground">Owes {{ money(model.balance) }} of {{ money(model.credit_limit) }} allowed</span>
        </p>
        <Button type="button" size="sm" variant="ghost" :aria-label="`Remove ${model.name}`" @click="model = undefined">Remove</Button>
    </div>
    <div v-else class="grid gap-2">
        <div class="flex items-end gap-2">
            <FormField
                v-model="search"
                class="grow"
                label="Customer account"
                type="search"
                autocomplete="off"
                placeholder="Name or phone"
                @keydown.enter.prevent="find"
            />
            <Button type="button" variant="outline" :disabled="busy" @click="find">Find</Button>
        </div>
        <ErrorNote :message="error" />
        <ul v-if="found" class="divide-y rounded-md border bg-card" aria-label="Customers found">
            <li v-for="customer in found" :key="customer.id">
                <button type="button" class="w-full px-3 py-2 text-left text-sm hover:bg-accent" @click="choose(customer)">
                    <strong class="font-medium">{{ customer.name }}</strong>
                    <span class="text-muted-foreground"> {{ customer.phone }}</span>
                </button>
            </li>
            <li v-if="!found.length" class="px-3 py-2 text-sm">Nobody found.</li>
        </ul>
    </div>
</template>

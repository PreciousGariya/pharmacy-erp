<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import SelectField from '@/components/SelectField.vue';
import { modes } from '@/lib/format';
import type { TenderForm } from '@/lib/types';

/** How an amount is paid, for every payment outside the point of sale. */
const model = defineModel<TenderForm>({ required: true });
</script>

<template>
    <FormField v-model="model.amount" label="Amount" inputmode="decimal" required />
    <SelectField
        v-model="model.mode"
        label="Paid by"
        :options="(['cash', 'upi', 'card', 'bank_transfer'] as const).map((value) => ({ value, label: modes[value] }))"
    />
    <FormField v-if="model.mode !== 'cash'" v-model="model.reference" label="Reference" maxlength="100" required />
</template>

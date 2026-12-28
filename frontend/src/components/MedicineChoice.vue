<script setup lang="ts">
import MedicinePicker from '@/components/MedicinePicker.vue';
import { Button } from '@/components/ui/button';
import type { Medicine } from '@/lib/types';

/** Something read from paper for which a person says which medicine it is. */
defineProps<{ written: string; suggestions: Medicine[] }>();
const emit = defineEmits<{ choose: [medicine: Medicine]; skip: [] }>();
</script>

<template>
    <fieldset class="grid gap-3 rounded-md border border-primary p-3">
        <legend class="px-1 text-sm font-medium">Which medicine is “{{ written }}”?</legend>
        <div class="flex flex-wrap gap-2">
            <Button v-for="medicine in suggestions" :key="medicine.id" type="button" size="sm" variant="outline" @click="emit('choose', medicine)">
                {{ medicine.name }}
            </Button>
            <Button type="button" size="sm" variant="ghost" @click="emit('skip')">Leave out<span class="sr-only"> {{ written }}</span></Button>
        </div>
        <MedicinePicker label="Find another medicine" @select="(medicine) => emit('choose', medicine)" />
    </fieldset>
</template>

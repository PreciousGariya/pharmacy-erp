<script setup lang="ts">
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';

/** What surrounds every list: its error, its loading and empty states, and the button for more. */
defineProps<{ items: unknown[] | undefined; busy: boolean; error: string; next: string | undefined; empty: string }>();
const emit = defineEmits<{ more: [] }>();
</script>

<template>
    <ErrorNote :message="error" class="mb-4" />
    <p v-if="!items && busy" role="status">Loading…</p>
    <p v-else-if="items && !items.length" role="status" class="rounded-lg border bg-card p-5 text-sm">{{ empty }}</p>
    <div v-else-if="items" class="rounded-lg border bg-card"><slot /></div>
    <Button v-if="next" variant="outline" class="mt-4" :disabled="busy" @click="emit('more')">Show more</Button>
</template>

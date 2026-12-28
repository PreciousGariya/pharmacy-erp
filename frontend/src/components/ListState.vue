<script setup lang="ts">
import { Inbox } from '@lucide/vue';
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';

/** What surrounds every list: its error, its loading and empty states, and the button for more. */
defineProps<{ items: unknown[] | undefined; busy: boolean; error: string; next: string | undefined; empty: string }>();
const emit = defineEmits<{ more: [] }>();
</script>

<template>
    <ErrorNote :message="error" class="mb-4" />
    <div v-if="!items && busy" role="status" class="panel grid gap-4 p-5">
        <span class="sr-only">Loading…</span>
        <span v-for="width in ['w-2/3', 'w-1/2', 'w-3/5', 'w-2/5']" :key="width" class="h-4 animate-pulse rounded bg-secondary" :class="width" />
    </div>
    <div v-else-if="items && !items.length" class="panel grid justify-items-center gap-3 px-5 py-12 text-center">
        <Inbox class="size-8 text-muted-foreground" aria-hidden="true" />
        <p role="status" class="text-sm">{{ empty }}</p>
    </div>
    <div v-else-if="items" class="panel overflow-hidden"><slot /></div>
    <Button v-if="next" variant="outline" class="mt-4" :disabled="busy" @click="emit('more')">Show more</Button>
</template>

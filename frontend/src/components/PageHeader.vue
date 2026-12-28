<script setup lang="ts">
defineProps<{ title: string; description?: string }>();
</script>

<template>
    <header class="mb-6 flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
        <div class="min-w-0">
            <h1 class="text-2xl font-semibold tracking-tight">{{ title }}</h1>
            <p v-if="description" class="mt-1 max-w-prose text-sm text-muted-foreground">{{ description }}</p>
        </div>
        <div class="flex flex-wrap items-center gap-2"><slot /></div>
    </header>
</template>

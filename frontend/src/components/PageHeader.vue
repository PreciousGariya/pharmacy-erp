<script setup lang="ts">
defineProps<{ title: string; description?: string }>();
</script>

<template>
    <header class="mb-6 flex flex-wrap items-start justify-between gap-3">
        <div>
            <h1 class="text-2xl font-semibold tracking-tight">{{ title }}</h1>
            <p v-if="description" class="mt-1 text-sm text-muted-foreground">{{ description }}</p>
        </div>
        <slot />
    </header>
</template>

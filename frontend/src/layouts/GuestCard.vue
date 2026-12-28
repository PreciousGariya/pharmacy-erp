<script setup lang="ts">
defineProps<{ title: string }>();
</script>

<template>
    <main class="grid min-h-screen place-items-center p-4">
        <div class="w-full max-w-sm rounded-lg border bg-card p-6 shadow-sm">
            <p class="text-sm font-medium text-primary">Pharmacy ERP</p>
            <h1 class="mb-5 mt-1 text-xl font-semibold">{{ title }}</h1>
            <slot />
        </div>
    </main>
</template>

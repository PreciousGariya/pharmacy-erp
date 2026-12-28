<script setup lang="ts">
defineProps<{ message: string }>();
</script>

<template>
    <p v-if="message" role="alert" class="rounded-md border border-destructive/40 px-3 py-2 text-sm text-destructive">
        {{ message }}
    </p>
</template>

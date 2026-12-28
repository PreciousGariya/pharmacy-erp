<script setup lang="ts">
import { onErrorCaptured, ref } from 'vue';
import { useRouter } from 'vue-router';
import { Button } from '@/components/ui/button';

const failed = ref('');
const show = (error: unknown) => {
    failed.value = error instanceof Error ? error.message : 'Something went wrong.';
};

useRouter().onError(show);
onErrorCaptured(show);

const reload = () => location.reload();
</script>

<template>
    <main v-if="failed" class="mx-auto grid min-h-screen max-w-md place-content-center gap-4 p-6 text-center">
        <h1 class="text-xl font-semibold">This page didn’t load</h1>
        <p role="alert">{{ failed }}</p>
        <Button @click="reload">Reload</Button>
    </main>
    <RouterView v-else />
</template>

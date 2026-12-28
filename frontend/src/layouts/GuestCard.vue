<script setup lang="ts">
import { Pill } from '@lucide/vue';

defineProps<{ title: string }>();
const points = [
    ['Sell from the right batch', 'The batch that expires first is sold first.'],
    ['Know your stock', 'What you have, where it is and when it expires.'],
    ['Keep the books in step', 'Every sale, purchase and payment enters them.'],
];
</script>

<template>
    <div class="grid min-h-screen lg:grid-cols-2">
        <aside class="hidden flex-col justify-between bg-accent-foreground p-12 text-white lg:flex">
            <p class="flex items-center gap-2.5 font-semibold">
                <span class="grid size-8 place-items-center rounded-md bg-white/15"><Pill class="size-4" aria-hidden="true" /></span>
                Pharmacy ERP
            </p>
            <dl class="grid max-w-md gap-8">
                <div v-for="[point, detail] in points" :key="point">
                    <dt class="text-xl font-semibold">{{ point }}</dt>
                    <dd class="mt-1 text-white/85">{{ detail }}</dd>
                </div>
            </dl>
            <p class="text-sm text-white/85">For retail, hospital and wholesale pharmacies</p>
        </aside>
        <main class="grid place-items-center p-4">
            <div class="w-full max-w-sm">
                <p class="text-sm font-medium text-primary lg:hidden">Pharmacy ERP</p>
                <h1 class="mt-1 mb-6 text-2xl font-semibold tracking-tight">{{ title }}</h1>
                <slot />
            </div>
        </main>
    </div>
</template>

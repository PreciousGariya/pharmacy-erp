<script setup lang="ts">
import { computed, ref } from 'vue';
import { formatDate, money } from '@/lib/format';

/** One column for each day, from zero. Hover or focus a day for its figures. */
const props = defineProps<{ days: { day: string; total: number; invoices: number }[] }>();
const chosen = ref<number>();

/** The next round number above the highest day. */
const top = computed(() => {
    const most = Math.max(...props.days.map(({ total }) => total), 0);
    const unit = 10 ** Math.floor(Math.log10(most || 1));

    return [1, 2, 5, 10].map((step) => step * unit).find((step) => step >= most) ?? unit;
});
const compact = new Intl.NumberFormat('en-IN', { style: 'currency', currency: 'INR', notation: 'compact', maximumFractionDigits: 1 });
const short = new Intl.DateTimeFormat('en-IN', { day: 'numeric', month: 'short', timeZone: 'UTC' });
const height = (total: number) => `${(Math.max(total, 0) / top.value) * 100}%`;
</script>

<template>
    <div class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 text-xs text-muted-foreground" @mouseleave="chosen = undefined">
        <div class="flex h-44 flex-col justify-between text-right tabular-nums" aria-hidden="true">
            <span class="-mt-2">{{ compact.format(top) }}</span>
            <span>{{ compact.format(top / 2) }}</span>
            <span class="-mb-2">{{ compact.format(0) }}</span>
        </div>
        <div class="relative h-44">
            <div class="absolute inset-0 flex flex-col justify-between" aria-hidden="true">
                <span v-for="line in 3" :key="line" class="border-t" />
            </div>
            <ul class="absolute inset-0 flex">
                <li v-for="(day, index) in days" :key="day.day" class="relative flex min-w-0 flex-1 items-end justify-center">
                    <button
                        type="button"
                        class="absolute inset-0 rounded-sm"
                        :class="{ 'bg-secondary/70': chosen === index }"
                        :aria-label="`${formatDate(day.day)}: ${money(String(day.total))} from ${day.invoices} invoices`"
                        @mouseenter="chosen = index"
                        @focus="chosen = index"
                        @blur="chosen = undefined"
                    />
                    <span class="pointer-events-none relative w-3/5 max-w-6 rounded-t-[4px] bg-primary" :style="{ height: height(day.total) }" />
                    <span
                        v-if="chosen === index"
                        class="pointer-events-none absolute top-0 z-10 rounded-md border bg-card px-3 py-2 whitespace-nowrap text-foreground shadow-md"
                        :class="index < days.length / 2 ? 'left-full' : 'right-full'"
                        aria-hidden="true"
                    >
                        <strong class="block text-sm font-semibold">{{ money(String(day.total)) }}</strong>
                        {{ formatDate(day.day) }}, {{ day.invoices }} {{ day.invoices === 1 ? 'invoice' : 'invoices' }}
                    </span>
                </li>
            </ul>
        </div>
        <span />
        <div class="mt-2 flex" aria-hidden="true">
            <span v-for="(day, index) in days" :key="day.day" class="min-w-0 flex-1 text-center whitespace-nowrap">
                <template v-if="(days.length - 1 - index) % 3 === 0">{{ short.format(new Date(day.day)) }}</template>
            </span>
        </div>
    </div>
</template>

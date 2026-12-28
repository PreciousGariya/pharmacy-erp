<script setup lang="ts">
import { Check, ChevronRight } from '@lucide/vue';
import { useStorage } from '@vueuse/core';
import { computed, onMounted, ref } from 'vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import type { Company } from '@/lib/types';
import { useSession } from '@/stores/session';

/** What a new pharmacy must do before its first sale. Each step looks at the real data, and the guide goes when all are done. */
const session = useSession();
const { run } = useRequest();
const hidden = useStorage<number[]>('hidden-setup-guide', []);
const tenant = session.context!.tenant.id;
const steps = ref<{ to: string; title: string; detail: string; done: boolean }[]>([]);
const done = computed(() => steps.value.filter((step) => step.done).length);

onMounted(async () => {
    if (hidden.value.includes(tenant)) {
        return;
    }
    // Without an answer there is simply no guide...
    await run(async () => {
        // Who manages people often can't touch goods. Then the last two steps are someone else's...
        const some = async (permission: string, path: string) =>
            session.here(permission) ? (await api<{ data: unknown[] }>('GET', path)).data.length > 0 : undefined;
        const [company, members, medicines, stock] = await Promise.all([
            api<{ data: Company }>('GET', '/company'),
            api<{ data: unknown[] }>('GET', '/members'),
            some('medicines.create', '/medicines'),
            some('inventory.adjust', '/inventory/balances'),
        ]);
        const branch = session.branch;
        steps.value = [
            {
                to: '/company',
                title: 'Add your company details',
                detail: 'Address, tax numbers and logo for your invoices.',
                done: !!company.data.address,
            },
            {
                to: '/branches',
                title: 'Complete your branch',
                detail: 'Address, drug licence and invoice prefix.',
                done: !!(branch?.address && branch.drug_licence && branch.invoice_prefix),
            },
            { to: '/members', title: 'Invite your team', detail: 'Each person gets a sign-in and a role. A branch manager adds medicines and stock.', done: members.data.length > 1 },
            ...(medicines === undefined
                ? []
                : [{ to: '/medicines', title: 'Add your medicines', detail: 'One by one, or all at once from a file.', done: medicines }]),
            ...(stock === undefined
                ? []
                : [{ to: '/adjustments', title: 'Bring in your opening stock', detail: 'From a file. Someone else approves it.', done: stock }]),
        ];
    });
});
</script>

<template>
    <section v-if="steps.length && done < steps.length && !hidden.includes(tenant)" aria-labelledby="setup-title" class="panel mb-6 p-5">
        <div class="flex items-start justify-between gap-4">
            <div>
                <h2 id="setup-title" class="font-semibold">Set up your pharmacy</h2>
                <p class="mt-1 text-sm text-muted-foreground">{{ done }} of {{ steps.length }} steps done</p>
            </div>
            <Button variant="ghost" size="sm" @click="hidden = [...hidden, tenant]">Hide</Button>
        </div>
        <ol class="mt-3 divide-y">
            <li v-for="(step, index) in steps" :key="step.to">
                <RouterLink :to="step.to" class="flex items-center gap-3 rounded-md px-2 py-3 hover:bg-secondary">
                    <span
                        class="grid size-7 shrink-0 place-items-center rounded-full text-xs font-semibold"
                        :class="step.done ? 'bg-success-tint text-success' : 'bg-secondary'"
                    >
                        <Check v-if="step.done" class="size-4" aria-label="Done" />
                        <template v-else>{{ index + 1 }}</template>
                    </span>
                    <span class="text-sm">
                        <span class="block font-medium">{{ step.title }}</span>
                        <span class="text-muted-foreground">{{ step.detail }}</span>
                    </span>
                    <ChevronRight class="ml-auto size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                </RouterLink>
            </li>
        </ol>
    </section>
</template>

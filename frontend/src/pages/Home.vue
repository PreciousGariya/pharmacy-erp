<script setup lang="ts">
import { onMounted, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import PageHeader from '@/components/PageHeader.vue';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

const session = useSession();
const { error, run } = useRequest();
const kinds: Record<string, { to: string; text: string }> = {
    recalled: { to: '/recalls', text: 'recalled batches still in stock' },
    expired: { to: '/expiry', text: 'expired batches in stock' },
    expiring: { to: '/expiry', text: 'batches that expire within 90 days' },
    low_stock: { to: '/expiry', text: 'medicines below their reorder level' },
    online_orders_waiting: { to: '/online-orders', text: 'online orders to answer' },
    prescriptions_waiting: { to: '/prescriptions', text: 'prescriptions to check' },
    licences_ending: { to: '/compliance', text: 'licences ended or ending within 60 days' },
    reviews_due: { to: '/compliance', text: 'sign-offs to check again within 60 days' },
};
const alerts = ref<{ kind: string; count: number }[]>([]);
onMounted(() =>
    run(async () => {
        alerts.value = (await api<{ data: typeof alerts.value }>('GET', '/alerts')).data;
    }),
);
</script>

<template>
    <PageHeader :title="session.context!.tenant.name" />
    <p
        v-if="session.can('users.manage') && !session.me!.user.two_factor"
        class="mb-4 max-w-xl rounded-lg border bg-card p-4 text-sm"
    >
        Your account can manage other people’s access.
        <RouterLink to="/security" class="text-primary underline underline-offset-4">
            Protect it with two-factor sign-in
        </RouterLink>
    </p>
    <ErrorNote :message="error" class="mb-4 max-w-xl" />
    <section v-if="alerts.length" aria-labelledby="alerts-title" class="mb-4 max-w-xl rounded-lg border bg-card p-5">
        <h2 id="alerts-title" class="mb-2 font-medium">Needs attention</h2>
        <ul class="grid gap-1 text-sm">
            <li v-for="alert in alerts" :key="alert.kind">
                <RouterLink :to="kinds[alert.kind]!.to" class="underline underline-offset-4">{{ alert.count }} {{ kinds[alert.kind]!.text }}</RouterLink>
            </li>
        </ul>
    </section>
    <dl class="grid max-w-xl grid-cols-[max-content_1fr] gap-x-6 gap-y-3 rounded-lg border bg-card p-5 text-sm">
        <dt class="text-muted-foreground">Working in</dt>
        <dd>{{ session.branch ? `${session.branch.name} (${session.branch.code})` : 'No active branch' }}</dd>
        <template v-if="session.branch?.address">
            <dt class="text-muted-foreground">Address</dt>
            <dd class="whitespace-pre-line">{{ session.branch.address }}</dd>
        </template>
        <dt class="text-muted-foreground">Pharmacy type</dt>
        <dd class="capitalize">{{ session.context!.tenant.mode }}</dd>
        <dt class="text-muted-foreground">Time zone</dt>
        <dd>{{ session.context!.tenant.timezone }}</dd>
        <dt class="text-muted-foreground">Signed in as</dt>
        <dd>{{ session.me!.user.email }}</dd>
    </dl>
</template>

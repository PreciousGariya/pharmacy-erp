<script setup lang="ts">
import { ArrowRight, Boxes, Building, ChartColumn, CircleCheck, FileHeart, PackageCheck, Pill, ScanBarcode, ShieldCheck, TriangleAlert, Undo2, Users } from '@lucide/vue';
import { computed, onMounted, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import PageHeader from '@/components/PageHeader.vue';
import SalesTrend from '@/components/SalesTrend.vue';
import SetupGuide from '@/components/SetupGuide.vue';
import { api } from '@/lib/api';
import { formatDate, money, today } from '@/lib/format';
import { useRequest } from '@/lib/request';
import { allowed, buyers } from '@/router';
import { useSession } from '@/stores/session';

const session = useSession();
const attention = useRequest();
const figures = useRequest();
const kinds: Record<string, { to: string; text: string; urgent?: boolean }> = {
    recalled: { to: '/recalls', text: 'recalled batches still in stock', urgent: true },
    expired: { to: '/expiry', text: 'expired batches in stock', urgent: true },
    expiring: { to: '/expiry', text: 'batches that expire within 90 days' },
    low_stock: { to: '/expiry', text: 'medicines below their reorder level' },
    online_orders_waiting: { to: '/online-orders', text: 'online orders to answer' },
    prescriptions_waiting: { to: '/prescriptions', text: 'prescriptions to check' },
    licences_ending: { to: '/compliance', text: 'licences ended or ending within 60 days', urgent: true },
    reviews_due: { to: '/compliance', text: 'sign-offs to check again within 60 days' },
};
const alerts = ref<{ kind: string; count: number }[]>();

const now = today(session.context!.tenant.timezone);
/** The last 14 days, oldest first. A day without sales is one with zero. */
const days = ref<{ day: string; total: number; invoices: number }[]>();
const sum = (part: { total: number }[]) => part.reduce((total, day) => total + day.total, 0);
const week = computed(() => sum(days.value?.slice(7) ?? []));
const before = computed(() => sum(days.value?.slice(0, 7) ?? []));
const change = computed(() => (before.value > 0 ? Math.round((week.value / before.value - 1) * 100) : undefined));
const last = computed(() => days.value?.at(-1));

const actions = computed(() =>
    [
        { to: '/pos', label: 'New sale', icon: ScanBarcode, here: 'sales.post' },
        { to: '/sales', label: 'Take goods back', icon: Undo2, here: 'sales.return' },
        { to: '/prescriptions', label: 'Prescriptions', icon: FileHeart, here: 'prescriptions.view' },
        { to: '/goods-receipts', label: 'Receive goods', icon: PackageCheck, here: buyers },
        { to: '/medicines', label: 'Find a medicine', icon: Pill, here: 'medicines.view' },
        { to: '/stock', label: 'Check stock', icon: Boxes, here: 'inventory.view' },
        { to: '/reports', label: 'Reports', icon: ChartColumn, here: 'reports.view' },
        { to: '/members', label: 'Manage people', icon: Users, permission: 'users.manage' },
        { to: '/company', label: 'Company details', icon: Building, permission: 'branches.manage' },
    ]
        .filter(allowed)
        .slice(0, 6),
);

onMounted(() => {
    void attention.run(async () => {
        alerts.value = (await api<{ data: { kind: string; count: number }[] }>('GET', '/alerts')).data;
    });
    if (session.here('reports.view')) {
        void figures.run(async () => {
            const dates = Array.from({ length: 14 }, (_, index) =>
                new Date(Date.parse(now) - (13 - index) * 86_400_000).toISOString().slice(0, 10),
            );
            const { data } = await api<{ data: { day: string; total: string; invoices: number }[] }>(
                'GET',
                `/reports/sales_by_day?from=${dates[0]}&to=${now}`,
            );
            days.value = dates.map((date) => {
                const row = data.find(({ day }) => day === date);
                return { day: date, total: Number(row?.total ?? 0), invoices: row?.invoices ?? 0 };
            });
        });
    }
});
</script>

<template>
    <PageHeader
        :title="session.context!.tenant.name"
        :description="`${session.branch ? `${session.branch.name} (${session.branch.code})` : 'No active branch'}, ${formatDate(now)}`"
    />
    <p v-if="session.can('users.manage') && !session.me!.user.two_factor" class="panel mb-6 flex items-center gap-3 px-5 py-3 text-sm">
        <ShieldCheck class="size-5 shrink-0 text-primary" aria-hidden="true" />
        <span>
            Your account can manage other people’s access.
            <RouterLink to="/security" class="font-medium text-primary underline underline-offset-4">Protect it with two-factor sign-in</RouterLink>
        </span>
    </p>
    <SetupGuide v-if="session.can('branches.manage') && session.can('users.manage')" />

    <nav v-if="actions.length" aria-label="Quick actions" class="mb-6 grid grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-3">
        <RouterLink
            v-for="action in actions"
            :key="action.to"
            :to="action.to"
            class="panel flex items-center gap-3 p-4 text-sm font-medium transition-colors hover:border-primary hover:bg-accent"
        >
            <component :is="action.icon" class="size-5 shrink-0 text-primary" aria-hidden="true" />
            {{ action.label }}
        </RouterLink>
    </nav>

    <ErrorNote :message="figures.error.value" class="mb-6" />
    <div class="grid items-start gap-6 lg:grid-cols-3">
        <section v-if="days" aria-labelledby="sales-title" class="panel p-5 lg:col-span-2">
            <div class="flex items-center justify-between gap-4">
                <h2 id="sales-title" class="font-semibold">Sales, last 14 days</h2>
                <RouterLink to="/reports/sales_by_day" class="flex items-center gap-1 text-sm text-primary hover:underline">
                    See the report <ArrowRight class="size-4" aria-hidden="true" />
                </RouterLink>
            </div>
            <dl class="my-5 grid grid-cols-2 gap-4 sm:grid-cols-3">
                <div>
                    <dt class="text-sm text-muted-foreground">Today</dt>
                    <dd class="text-2xl font-semibold tabular-nums">{{ money(String(last!.total)) }}</dd>
                </div>
                <div>
                    <dt class="text-sm text-muted-foreground">Invoices today</dt>
                    <dd class="text-2xl font-semibold tabular-nums">{{ last!.invoices }}</dd>
                </div>
                <div>
                    <dt class="text-sm text-muted-foreground">Last 7 days</dt>
                    <dd class="text-2xl font-semibold tabular-nums">{{ money(String(week)) }}</dd>
                    <dd v-if="change !== undefined" class="text-xs text-muted-foreground">
                        {{ change >= 0 ? 'Up' : 'Down' }} {{ Math.abs(change) }}% on the 7 days before
                    </dd>
                </div>
            </dl>
            <SalesTrend :days />
            <p class="mt-3 text-xs text-muted-foreground">With GST, less returns.</p>
        </section>

        <section aria-labelledby="alerts-title" class="panel p-5" :class="{ 'lg:col-span-3': !days && !figures.busy.value }">
            <h2 id="alerts-title" class="font-semibold">Needs attention</h2>
            <ErrorNote :message="attention.error.value" class="mt-3" />
            <ul v-if="alerts?.length" class="mt-3 grid gap-1 text-sm">
                <li v-for="alert in alerts" :key="alert.kind">
                    <RouterLink :to="kinds[alert.kind]!.to" class="-mx-2 flex items-center gap-3 rounded-md px-2 py-2 hover:bg-secondary">
                        <TriangleAlert class="size-4 shrink-0" :class="kinds[alert.kind]!.urgent ? 'text-destructive' : 'text-warning'" aria-hidden="true" />
                        <span><strong class="font-semibold tabular-nums">{{ alert.count }}</strong> {{ kinds[alert.kind]!.text }}</span>
                    </RouterLink>
                </li>
            </ul>
            <p v-else-if="alerts" class="mt-3 flex items-center gap-2 text-sm text-muted-foreground">
                <CircleCheck class="size-4 text-success" aria-hidden="true" /> Nothing right now.
            </p>
        </section>
    </div>
</template>

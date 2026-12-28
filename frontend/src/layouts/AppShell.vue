<script setup lang="ts">
import {
    ArrowLeftRight,
    BadgeCheck,
    BookLock,
    BookOpen,
    Boxes,
    BedDouble,
    Building,
    Building2,
    ChartColumn,
    CalendarClock,
    ClipboardCheck,
    ClipboardList,
    Contact,
    Factory,
    FileHeart,
    HeartPulse,
    House,
    IndianRupee,
    LogOut,
    MapPin,
    Megaphone,
    Menu,
    PackageCheck,
    Pill,
    Plug,
    Receipt,
    ReceiptText,
    ScanBarcode,
    ScanText,
    ScrollText,
    Server,
    ShieldCheck,
    ShoppingBag,
    Store,
    Users,
    Wallet,
} from '@lucide/vue';
import { computed, nextTick, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';
import { useRequest } from '@/lib/request';
import { allowed, buyers, cashiers, connectors, inspectors, readers, sellers, shopkeepers, wardStaff } from '@/router';
import { useSession } from '@/stores/session';

const route = useRoute();
const router = useRouter();
const session = useSession();
const { busy, error, run } = useRequest();
const menuOpen = ref(false);
const main = ref<HTMLElement>();

const links = computed(() =>
    [
        { to: '/', label: 'Home', icon: House },
        { to: '/pos', label: 'Point of sale', icon: ScanBarcode, here: 'sales.post' },
        { to: '/sales', label: 'Sales', icon: Receipt, here: sellers },
        { to: '/online-orders', label: 'Online orders', icon: ShoppingBag, here: 'sales.post' },
        { to: '/customers', label: 'Customers', icon: Contact, here: sellers },
        { to: '/cash-shifts', label: 'Cash shifts', icon: Wallet, here: cashiers },
        { to: '/prescriptions', label: 'Prescriptions', icon: FileHeart, here: 'prescriptions.view' },
        { to: '/register', label: 'Register', icon: BookLock, here: 'prescriptions.view' },
        { to: '/patients', label: 'Hospital patients', icon: HeartPulse, here: 'prescriptions.view' },
        { to: '/wards', label: 'Wards', icon: BedDouble, here: wardStaff },
        { to: '/medicines', label: 'Medicines', icon: Pill, here: 'medicines.view' },
        { to: '/stock', label: 'Stock', icon: Boxes, here: 'inventory.view' },
        { to: '/expiry', label: 'Expiry and low stock', icon: CalendarClock, here: 'inventory.view' },
        { to: '/recalls', label: 'Recalls', icon: Megaphone, here: 'inventory.view' },
        { to: '/adjustments', label: 'Counts and corrections', icon: ClipboardCheck, here: 'inventory.view' },
        { to: '/locations', label: 'Locations', icon: MapPin, here: 'inventory.view' },
        { to: '/transfers', label: 'Transfers', icon: ArrowLeftRight, here: 'inventory.view' },
        { to: '/suppliers', label: 'Suppliers', icon: Factory, here: buyers },
        { to: '/purchase-orders', label: 'Purchase orders', icon: ClipboardList, here: buyers },
        { to: '/goods-receipts', label: 'Goods received', icon: PackageCheck, here: buyers },
        {
            to: '/supplier-invoices',
            label: 'Supplier invoices',
            icon: ReceiptText,
            here: ['purchase.create', 'finance.cost.view'],
        },
        { to: '/payments', label: 'Payments', icon: IndianRupee, here: 'payments.approve' },
        { to: '/books', label: 'Books', icon: BookOpen, here: 'payments.approve' },
        { to: '/reports', label: 'Reports', icon: ChartColumn, here: readers },
        { to: '/compliance', label: 'Compliance', icon: BadgeCheck, here: inspectors },
        { to: '/online-shop', label: 'Online shop', icon: Store, here: shopkeepers },
        { to: '/integrations', label: 'Hospital systems', icon: Plug, here: connectors },
        { to: '/assistant', label: 'Assistant', icon: ScanText, permission: 'integration.manage' },
        { to: '/company', label: 'Company', icon: Building, permission: 'branches.manage' },
        { to: '/branches', label: 'Branches', icon: Building2, permission: 'branches.manage' },
        { to: '/members', label: 'Members', icon: Users, permission: 'users.manage' },
        { to: '/roles', label: 'Roles', icon: ShieldCheck, permission: 'users.manage' },
        { to: '/audit', label: 'Audit trail', icon: ScrollText, permission: 'audit.view' },
        { to: '/platform', label: 'Service', icon: Server, platform: true },
    ].filter(allowed),
);

// Screen reader and keyboard users start at the new page, not back at the menu...
watch(
    () => route.path,
    async () => {
        menuOpen.value = false;
        await nextTick();
        main.value?.focus();
    },
);

async function choose(tenantId: number, branchId: number | null) {
    await run(() => session.choose(tenantId, branchId));
    if (!allowed(route.meta)) {
        await router.push('/');
    }
}

async function signOut() {
    if (await run(session.signOut)) {
        await router.push('/sign-in');
    }
}

const selected = (event: Event) => Number((event.target as HTMLSelectElement).value);
</script>

<template>
    <a
        href="#content"
        class="sr-only z-50 rounded-md bg-primary px-3 py-2 text-primary-foreground focus:not-sr-only focus:absolute focus:left-2 focus:top-2"
    >
        Skip to content
    </a>
    <div class="min-h-screen md:grid md:grid-cols-[15rem_1fr]">
        <aside class="print:hidden border-b bg-card md:border-b-0 md:border-r">
            <div class="flex h-14 items-center justify-between px-4">
                <span class="flex min-w-0 items-center gap-2 font-semibold text-primary">
                    <img
                        v-if="session.context?.logo_id"
                        :src="`/api/v1/company/logos/${session.context.logo_id}`"
                        alt=""
                        class="size-8 rounded bg-white object-contain"
                    />
                    <span class="truncate">{{ session.context?.logo_id ? session.context.tenant.name : 'Pharmacy ERP' }}</span>
                </span>
                <Button
                    variant="ghost"
                    size="icon"
                    class="md:hidden"
                    aria-label="Menu"
                    aria-controls="navigation"
                    :aria-expanded="menuOpen"
                    @click="menuOpen = !menuOpen"
                >
                    <Menu />
                </Button>
            </div>
            <nav id="navigation" aria-label="Main" class="p-2 md:block" :class="menuOpen ? 'block' : 'hidden'">
                <ul class="grid gap-1">
                    <li v-for="link in links" :key="link.to">
                        <RouterLink
                            :to="link.to"
                            class="flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-accent"
                            exact-active-class="bg-accent font-medium text-accent-foreground"
                        >
                            <component :is="link.icon" class="size-4" aria-hidden="true" />
                            {{ link.label }}
                        </RouterLink>
                    </li>
                </ul>
            </nav>
        </aside>

        <div class="min-w-0">
            <header class="flex min-h-14 print:hidden flex-wrap items-center gap-3 border-b bg-card px-4 py-2">
                <template v-if="session.context">
                    <label v-if="session.me!.tenants.length > 1" class="flex items-center gap-2 text-sm">
                        <span class="sr-only">Organization</span>
                        <select
                            class="select"
                            :value="session.context.tenant.id"
                            :disabled="busy"
                            @change="choose(selected($event), null)"
                        >
                            <option v-for="tenant in session.me!.tenants" :key="tenant.id" :value="tenant.id">
                                {{ tenant.name }}
                            </option>
                        </select>
                    </label>
                    <span v-else class="text-sm font-medium">{{ session.context.tenant.name }}</span>
                    <label v-if="session.context.branches.length" class="flex items-center gap-2 text-sm">
                        <span class="text-muted-foreground">Branch</span>
                        <select
                            class="select"
                            :value="session.context.branch_id"
                            :disabled="busy"
                            @change="choose(session.context.tenant.id, selected($event))"
                        >
                            <option v-for="item in session.context.branches" :key="item.id" :value="item.id">
                                {{ item.name }}
                            </option>
                        </select>
                    </label>
                </template>
                <div class="ml-auto flex items-center gap-3">
                    <RouterLink to="/security" class="text-sm underline underline-offset-4">
                        <span class="sr-only">Security settings of </span>{{ session.me?.user.name }}
                    </RouterLink>
                    <Button variant="outline" size="sm" :disabled="busy" @click="signOut">
                        <LogOut aria-hidden="true" /> Sign out
                    </Button>
                </div>
            </header>

            <main id="content" ref="main" tabindex="-1" class="p-4 outline-none md:p-6 print:p-0">
                <ErrorNote :message="error" class="mb-4" />
                <!-- A new tenant or branch starts the page over, so no earlier data stays on screen... -->
                <RouterView
                    v-if="session.context || route.meta.platform || route.path === '/security'"
                    :key="`${session.context?.tenant.id}:${session.context?.branch_id}`"
                />
                <template v-else>
                    <h1 class="text-2xl font-semibold">No access yet</h1>
                    <p class="mt-2 max-w-prose text-muted-foreground">
                        Your account isn’t an active member of an organization. Ask your administrator to add you.
                    </p>
                    <label v-if="session.me?.tenants.length" class="mt-4 grid max-w-xs gap-1.5 text-sm">
                        Or choose another organization
                        <select class="select" @change="choose(selected($event), null)">
                            <option value="" selected disabled>Choose…</option>
                            <option v-for="tenant in session.me.tenants" :key="tenant.id" :value="tenant.id">
                                {{ tenant.name }}
                            </option>
                        </select>
                    </label>
                </template>
            </main>
        </div>
    </div>
</template>

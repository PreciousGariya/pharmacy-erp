import { createRouter, createWebHistory } from 'vue-router';
import { useSession } from './stores/session';

declare module 'vue-router' {
    interface RouteMeta {
        title: string;
        guest?: boolean;
        /** Anyone may open it, signed in or not. */
        public?: boolean;
        /** For who runs the service. It needs no organization. */
        platform?: boolean;
        /** Needed for the whole organization. */
        permission?: string;
        /** Needed in the selected branch: this permission, or one of these. */
        here?: string | string[];
    }
}

/** The page to open after signing in: only a path of this app, never another site such as `//evil.example`. */
export const nextPath = (next: unknown) => (typeof next === 'string' && /^\/(?![/\\])/.test(next) ? next : '/');

/** Anyone who buys, receives or pays. */
export const buyers = ['purchase.create', 'purchase.approve', 'purchase.post', 'payments.approve'];

/** Anyone who sells, takes goods back or accounts for the money. */
export const sellers = ['sales.create', 'sales.post', 'sales.return', 'payments.refund', 'payments.approve'];

/** Anyone who holds a cash drawer. */
export const cashiers = ['payments.collect', 'payments.refund', 'payments.approve'];

/** Anyone who may see how a branch stands with its compliance owner. */
export const inspectors = ['compliance.approve', 'branches.manage', 'prescriptions.verify', 'audit.view'];

/** Anyone who asks for or issues goods of a ward. */
export const wardStaff = ['ward.request', 'ward.issue'];

/** Anyone who connects a hospital's system or says what its codes mean. */
export const connectors = ['integration.manage', 'prescriptions.verify'];

/** Anyone who opens the online shop or decides what it offers. */
export const shopkeepers = ['branches.manage', 'medicines.update'];

/** Anyone with at least one report. */
export const readers = ['reports.view', 'inventory.view'];

/** Whether the user may open a page with this `meta`. The server checks every request again. */
export function allowed({
    permission,
    here,
    platform,
}: {
    permission?: string;
    here?: string | string[];
    platform?: boolean;
}): boolean {
    const session = useSession();

    return (!platform || !!session.me?.user.platform_admin) && (!permission || session.can(permission)) && (!here || [here].flat().some(session.here));
}

export const router = createRouter({
    history: createWebHistory(),
    routes: [
        {
            path: '/sign-in',
            component: () => import('./pages/SignIn.vue'),
            meta: { title: 'Sign in', guest: true },
        },
        {
            path: '/two-factor-challenge',
            component: () => import('./pages/TwoFactorChallenge.vue'),
            meta: { title: 'Enter your code', guest: true },
        },
        {
            path: '/forgot-password',
            component: () => import('./pages/ForgotPassword.vue'),
            meta: { title: 'Forgot password', guest: true },
        },
        {
            path: '/reset-password/:token',
            component: () => import('./pages/ResetPassword.vue'),
            meta: { title: 'Set password', guest: true },
        },
        {
            path: '/shop/:slug',
            component: () => import('./pages/Shop.vue'),
            meta: { title: 'Pharmacy shop', public: true },
        },
        {
            path: '/shop-order',
            component: () => import('./pages/ShopOrder.vue'),
            meta: { title: 'Your order', public: true },
        },
        {
            path: '/',
            component: () => import('./layouts/AppShell.vue'),
            children: [
                { path: '', component: () => import('./pages/Home.vue'), meta: { title: 'Home' } },
                {
                    path: 'pos',
                    component: () => import('./pages/PointOfSale.vue'),
                    meta: { title: 'Point of sale', here: 'sales.post' },
                },
                {
                    path: 'sales',
                    component: () => import('./pages/Sales.vue'),
                    meta: { title: 'Sales', here: sellers },
                },
                {
                    path: 'sales/:id(\\d+)',
                    component: () => import('./pages/SaleDetail.vue'),
                    meta: { title: 'Sale', here: sellers },
                },
                {
                    path: 'prescriptions',
                    component: () => import('./pages/Prescriptions.vue'),
                    meta: { title: 'Prescriptions', here: 'prescriptions.view' },
                },
                {
                    path: 'register',
                    component: () => import('./pages/Register.vue'),
                    meta: { title: 'Register of scheduled medicines', here: 'prescriptions.view' },
                },
                {
                    path: 'online-orders',
                    component: () => import('./pages/OnlineOrders.vue'),
                    meta: { title: 'Online orders', here: 'sales.post' },
                },
                {
                    path: 'online-shop',
                    component: () => import('./pages/OnlineShop.vue'),
                    meta: { title: 'Online shop', here: shopkeepers },
                },
                {
                    path: 'platform',
                    component: () => import('./pages/Platform.vue'),
                    meta: { title: 'Service', platform: true },
                },
                {
                    path: 'patients',
                    component: () => import('./pages/Patients.vue'),
                    meta: { title: 'Hospital patients', here: 'prescriptions.view' },
                },
                {
                    path: 'wards',
                    component: () => import('./pages/Wards.vue'),
                    meta: { title: 'Wards', here: wardStaff },
                },
                {
                    path: 'assistant',
                    component: () => import('./pages/Assistant.vue'),
                    meta: { title: 'Assistant', permission: 'integration.manage' },
                },
                {
                    path: 'integrations',
                    component: () => import('./pages/Integrations.vue'),
                    meta: { title: 'Hospital systems', here: connectors },
                },
                {
                    path: 'compliance',
                    component: () => import('./pages/Compliance.vue'),
                    meta: { title: 'Compliance', here: inspectors },
                },
                {
                    path: 'expiry',
                    component: () => import('./pages/Expiry.vue'),
                    meta: { title: 'Expiry and low stock', here: 'inventory.view' },
                },
                {
                    path: 'recalls',
                    component: () => import('./pages/Recalls.vue'),
                    meta: { title: 'Recalls', here: 'inventory.view' },
                },
                {
                    path: 'recalls/:id(\\d+)',
                    component: () => import('./pages/RecallDetail.vue'),
                    meta: { title: 'Recall', here: 'inventory.view' },
                },
                {
                    path: 'medicines',
                    component: () => import('./pages/Medicines.vue'),
                    meta: { title: 'Medicines', here: 'medicines.view' },
                },
                {
                    path: 'stock',
                    component: () => import('./pages/Stock.vue'),
                    meta: { title: 'Stock', here: 'inventory.view' },
                },
                {
                    path: 'adjustments',
                    component: () => import('./pages/Adjustments.vue'),
                    meta: { title: 'Counts and corrections', here: 'inventory.view' },
                },
                {
                    path: 'locations',
                    component: () => import('./pages/Locations.vue'),
                    meta: { title: 'Locations', here: 'inventory.view' },
                },
                {
                    path: 'suppliers',
                    component: () => import('./pages/Suppliers.vue'),
                    meta: { title: 'Suppliers', here: buyers },
                },
                {
                    path: 'purchase-orders',
                    component: () => import('./pages/PurchaseOrders.vue'),
                    meta: { title: 'Purchase orders', here: buyers },
                },
                {
                    path: 'goods-receipts',
                    component: () => import('./pages/GoodsReceipts.vue'),
                    meta: { title: 'Goods received', here: buyers },
                },
                {
                    path: 'supplier-invoices',
                    component: () => import('./pages/SupplierInvoices.vue'),
                    meta: { title: 'Supplier invoices', here: ['purchase.create', 'finance.cost.view'] },
                },
                {
                    path: 'transfers',
                    component: () => import('./pages/Transfers.vue'),
                    meta: { title: 'Transfers', here: 'inventory.view' },
                },
                {
                    path: 'suppliers/:id(\\d+)',
                    component: () => import('./pages/PartyAccount.vue'),
                    props: ({ params }) => ({ party: 'supplier', id: params.id }),
                    meta: { title: 'Supplier account', here: 'payments.approve' },
                },
                {
                    path: 'customers',
                    component: () => import('./pages/Customers.vue'),
                    meta: { title: 'Customers', here: sellers },
                },
                {
                    path: 'customers/:id(\\d+)',
                    component: () => import('./pages/PartyAccount.vue'),
                    props: ({ params }) => ({ party: 'customer', id: params.id }),
                    meta: { title: 'Customer account', here: ['payments.collect', 'payments.approve'] },
                },
                {
                    path: 'cash-shifts',
                    component: () => import('./pages/CashShifts.vue'),
                    meta: { title: 'Cash shifts', here: cashiers },
                },
                {
                    path: 'payments',
                    component: () => import('./pages/Payments.vue'),
                    meta: { title: 'Payments', here: 'payments.approve' },
                },
                {
                    path: 'books',
                    component: () => import('./pages/Books.vue'),
                    meta: { title: 'Books', here: 'payments.approve' },
                },
                {
                    path: 'reports/:key?',
                    component: () => import('./pages/Reports.vue'),
                    meta: { title: 'Reports', here: readers },
                },
                {
                    path: 'company',
                    component: () => import('./pages/Company.vue'),
                    meta: { title: 'Company', permission: 'branches.manage' },
                },
                {
                    path: 'branches',
                    component: () => import('./pages/Branches.vue'),
                    meta: { title: 'Branches', permission: 'branches.manage' },
                },
                {
                    path: 'members',
                    component: () => import('./pages/Members.vue'),
                    meta: { title: 'Members', permission: 'users.manage' },
                },
                {
                    path: 'roles',
                    component: () => import('./pages/Roles.vue'),
                    meta: { title: 'Roles', permission: 'users.manage' },
                },
                {
                    path: 'audit',
                    component: () => import('./pages/Audit.vue'),
                    meta: { title: 'Audit trail', permission: 'audit.view' },
                },
                { path: 'security', component: () => import('./pages/Security.vue'), meta: { title: 'Security' } },
                {
                    path: ':path(.*)*',
                    component: () => import('./pages/NotFound.vue'),
                    meta: { title: 'Page not found' },
                },
            ],
        },
    ],
});

router.beforeEach(async (to) => {
    if (to.meta.public) {
        return;
    }
    const session = useSession();
    if (!session.loaded) {
        await session.load();
    }

    if (!to.meta.guest && !session.me) {
        return { path: '/sign-in', query: to.path === '/' ? {} : { next: to.fullPath } };
    }
    if (to.path === '/sign-in' && session.me) {
        return '/';
    }
    if (!allowed(to.meta)) {
        return '/';
    }
});

router.afterEach((to) => {
    document.title = `${to.meta.title} · Pharmacy ERP`;
});

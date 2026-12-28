import {
    ArrowLeftRight,
    BadgeCheck,
    BedDouble,
    BookLock,
    BookOpen,
    Boxes,
    Building,
    Building2,
    CalendarClock,
    ChartColumn,
    ClipboardCheck,
    ClipboardList,
    Contact,
    Factory,
    FileHeart,
    HeartPulse,
    House,
    IndianRupee,
    MapPin,
    Megaphone,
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
import { type Component, computed } from 'vue';
import { allowed, buyers, cashiers, connectors, inspectors, readers, sellers, shopkeepers, wardStaff } from '@/router';

export interface Link {
    to: string;
    label: string;
    icon: Component;
    here?: string | string[];
    permission?: string;
    platform?: boolean;
}

/** Every page of the menu, grouped by the work it belongs to. */
const groups: { label: string; links: Link[] }[] = [
    { label: '', links: [{ to: '/', label: 'Home', icon: House }] },
    {
        label: 'Sell',
        links: [
            { to: '/pos', label: 'Point of sale', icon: ScanBarcode, here: 'sales.post' },
            { to: '/sales', label: 'Sales', icon: Receipt, here: sellers },
            { to: '/online-orders', label: 'Online orders', icon: ShoppingBag, here: 'sales.post' },
            { to: '/customers', label: 'Customers', icon: Contact, here: sellers },
            { to: '/cash-shifts', label: 'Cash shifts', icon: Wallet, here: cashiers },
        ],
    },
    {
        label: 'Patients',
        links: [
            { to: '/prescriptions', label: 'Prescriptions', icon: FileHeart, here: 'prescriptions.view' },
            { to: '/register', label: 'Register', icon: BookLock, here: 'prescriptions.view' },
            { to: '/patients', label: 'Hospital patients', icon: HeartPulse, here: 'prescriptions.view' },
            { to: '/wards', label: 'Wards', icon: BedDouble, here: wardStaff },
        ],
    },
    {
        label: 'Inventory',
        links: [
            { to: '/medicines', label: 'Medicines', icon: Pill, here: 'medicines.view' },
            { to: '/stock', label: 'Stock', icon: Boxes, here: 'inventory.view' },
            { to: '/expiry', label: 'Expiry and low stock', icon: CalendarClock, here: 'inventory.view' },
            { to: '/recalls', label: 'Recalls', icon: Megaphone, here: 'inventory.view' },
            { to: '/adjustments', label: 'Counts and corrections', icon: ClipboardCheck, here: 'inventory.view' },
            { to: '/locations', label: 'Locations', icon: MapPin, here: 'inventory.view' },
            { to: '/transfers', label: 'Transfers', icon: ArrowLeftRight, here: 'inventory.view' },
        ],
    },
    {
        label: 'Buy',
        links: [
            { to: '/suppliers', label: 'Suppliers', icon: Factory, here: buyers },
            { to: '/purchase-orders', label: 'Purchase orders', icon: ClipboardList, here: buyers },
            { to: '/goods-receipts', label: 'Goods received', icon: PackageCheck, here: buyers },
            {
                to: '/supplier-invoices',
                label: 'Supplier invoices',
                icon: ReceiptText,
                here: ['purchase.create', 'finance.cost.view'],
            },
        ],
    },
    {
        label: 'Money',
        links: [
            { to: '/payments', label: 'Payments', icon: IndianRupee, here: 'payments.approve' },
            { to: '/books', label: 'Books', icon: BookOpen, here: 'payments.approve' },
            { to: '/reports', label: 'Reports', icon: ChartColumn, here: readers },
        ],
    },
    {
        label: 'Set up',
        links: [
            { to: '/company', label: 'Company', icon: Building, permission: 'branches.manage' },
            { to: '/branches', label: 'Branches', icon: Building2, permission: 'branches.manage' },
            { to: '/members', label: 'Members', icon: Users, permission: 'users.manage' },
            { to: '/roles', label: 'Roles', icon: ShieldCheck, permission: 'users.manage' },
            { to: '/compliance', label: 'Compliance', icon: BadgeCheck, here: inspectors },
            { to: '/online-shop', label: 'Online shop', icon: Store, here: shopkeepers },
            { to: '/integrations', label: 'Hospital systems', icon: Plug, here: connectors },
            { to: '/assistant', label: 'Assistant', icon: ScanText, permission: 'integration.manage' },
            { to: '/audit', label: 'Audit trail', icon: ScrollText, permission: 'audit.view' },
            { to: '/platform', label: 'Service', icon: Server, platform: true },
        ],
    },
];

/** What this person may open here, without empty groups. */
export const useNav = () =>
    computed(() =>
        groups
            .map(({ label, links }) => ({ label, links: links.filter(allowed) }))
            .filter(({ links }) => links.length),
    );

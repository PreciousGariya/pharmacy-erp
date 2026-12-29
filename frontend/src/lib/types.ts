export interface Branch {
    id: number;
    code: string;
    name: string;
    address: string | null;
    phone: string | null;
    gstin: string | null;
    drug_licence: string | null;
    invoice_prefix: string | null;
    discount_limit: string;
    status: 'active' | 'inactive';
}

export interface Assignment {
    role_id: number;
    branch_id: number | null;
}

export interface Member {
    id: number;
    name: string;
    email: string;
    status: 'active' | 'disabled';
    roles: Assignment[];
    /** When their access ends by itself. */
    expires_at: string | null;
}

export interface Role {
    id: number;
    name: string;
    locked: boolean;
    permissions: string[];
}

export interface AuditEvent {
    id: number;
    actor_user_id: number | null;
    action: string;
    target_type: string | null;
    target_id: number | null;
    details: Record<string, unknown>;
    request_id: string | null;
    ip_address: string | null;
    created_at: string;
}

export interface Me {
    user: { id: number; name: string; email: string; two_factor: boolean; platform_admin: boolean };
    tenants: { id: number; name: string }[];
    context: {
        tenant: { id: number; name: string; mode: string; timezone: string };
        logo_id: number | null;
        branches: Branch[];
        branch_id: number | null;
        permissions: string[];
        tenant_permissions: string[];
    } | null;
}

export interface Unit {
    id: number;
    name: string;
    quantity: number;
    barcode: string | null;
    saleable: boolean;
}

export type Classification = 'unclassified' | 'over_the_counter' | 'schedule_h' | 'schedule_h1' | 'schedule_x';

export interface Medicine {
    id: number;
    sku: string;
    name: string;
    generic_name: string | null;
    form: string;
    manufacturer: string | null;
    classification: Classification;
    prescription_required: boolean;
    hsn_code: string | null;
    gst_rate: string | null;
    cold_chain: boolean;
    reorder_level: number | null;
    status: 'active' | 'discontinued';
    base_unit: string;
    units: Unit[];
    composition: { salt: string; strength: string }[];
}

export interface Batch {
    id: number;
    batch_no: string;
    expiry_printed: string;
    expires_on: string;
    mrp: string;
    price: string;
    price_quantity: number;
    status: 'active' | 'blocked' | 'recalled';
}

export type Bucket = 'saleable' | 'quarantine' | 'damaged';

export interface Location {
    id: number;
    code: string;
    name: string;
    storage: 'ambient' | 'refrigerated';
    status: 'active' | 'inactive';
}

export interface Balance {
    batch_id: number;
    medicine_id: number;
    medicine: string;
    base_unit: string;
    batch_no: string;
    expires_on: string;
    batch_status: Batch['status'];
    location_id: number;
    location: string;
    bucket: Bucket;
    quantity: number;
    reserved: number;
}

export interface Supplier {
    id: number;
    name: string;
    gstin: string | null;
    drug_licence: string | null;
    phone: string | null;
    email: string | null;
    address: string | null;
    credit_days: number;
    status: 'active' | 'inactive';
}

export interface PurchaseOrder {
    id: number;
    number: string;
    status: 'submitted' | 'approved' | 'rejected' | 'closed';
    supplier_id: number;
    supplier: string;
    notes: string | null;
    created_by: number;
    created_at: string;
    lines: {
        id: number;
        medicine_id: number;
        medicine: string;
        unit_name: string;
        unit_quantity: number;
        quantity: number;
        unit_price?: string;
        discount_percent?: string;
        gst_rate: string;
        received: number;
    }[];
}

export interface GoodsReceipt {
    id: number;
    number: string;
    status: 'draft' | 'posted' | 'cancelled';
    supplier_id: number;
    supplier: string;
    order_number: string | null;
    purchase_invoice_id: number | null;
    delivery_note: string | null;
    taxable?: string;
    tax?: string;
    created_at: string;
    lines: {
        id: number;
        medicine: string;
        base_unit: string;
        batch_no: string;
        unit_name: string;
        unit_quantity: number;
        quantity: number;
        free_quantity: number;
        returned: number;
        unit_price?: string;
    }[];
}

export type PaymentMode = 'cash' | 'upi' | 'card' | 'bank_transfer' | 'online';

export interface TenderForm {
    mode: PaymentMode;
    amount: string;
    reference: string;
}

export interface Customer {
    id: number;
    name: string;
    phone: string | null;
    email: string | null;
    gstin: string | null;
    address: string | null;
    credit_limit: string;
    /** What they owe. Below zero, it is their advance. */
    balance: string;
    kind: 'retail' | 'wholesale';
    drug_licence: string | null;
    licence_valid_until: string | null;
    credit_days: number;
    status: 'active' | 'inactive';
}

export interface OpenDocument {
    id: number;
    number: string;
    dated: string;
    total: string;
    open: string;
}

export interface CartItem {
    medicine_id: number;
    unit_id: number;
    quantity: number;
    discount_percent: string | null;
}

export interface Quote {
    lines: {
        medicine: string;
        base_unit: string;
        quantity: number;
        available: number;
        needs_prescription: boolean;
        total: string;
        parts: { batch_id: number; batch_no: string; expires_on: string; quantity: number }[];
        problem: string | null;
    }[];
    gross: string;
    discount: string;
    taxable: string;
    tax: string;
    total: string;
    /** The hospital patient's visit that the prescription is for. */
    encounter: { id: number; kind: 'opd' | 'ipd'; customer_id: number; hospital: string } | null;
}

export interface Prescription {
    id: number;
    number: string;
    status: 'recorded' | 'verified' | 'rejected';
    patient_name: string;
    patient_address: string | null;
    prescriber_name: string;
    prescriber_registration: string | null;
    issued_on: string;
    notes: string | null;
    decided_by: string | null;
    scans: { id: number; content_type: string; size: number }[];
    items: { id: number; medicine_id: number; medicine: string; base_unit: string; quantity: number; dispensed: number; dosage: string | null }[];
}

export interface OnlineOrder {
    id: number;
    number: string;
    status: 'placed' | 'accepted' | 'rejected' | 'cancelled' | 'collected' | 'expired';
    name: string;
    phone: string;
    estimate: string;
    reason: string | null;
    expires_at: string;
    sale_id: number | null;
    created_at: string;
    items: {
        medicine_id: number;
        medicine: string;
        unit_id: number;
        unit_name: string;
        unit_quantity: number;
        quantity: number;
        needs_prescription: boolean;
    }[];
}

export interface SaleSummary {
    id: number;
    number: string;
    sold_on: string;
    customer_name: string | null;
    customer_phone: string | null;
    discount: string;
    taxable: string;
    tax: string;
    total: string;
    returned: string;
    sold_by: string;
    created_at: string;
}

export interface Sale extends SaleSummary {
    seller: {
        name: string;
        address: string | null;
        phone: string | null;
        gstin: string | null;
        drug_licence: string | null;
        live?: boolean;
        /** Sales from before there were company profiles have none. */
        company?: Company;
    };
    prescription_number: string | null;
    /** Who had an account, as they were then. */
    buyer: { name: string; address: string | null; gstin: string | null; drug_licence: string | null } | null;
    due_on: string | null;
    items: {
        id: number;
        medicine_name: string;
        hsn_code: string | null;
        batch_no: string;
        expires_on: string;
        base_unit: string;
        quantity: number;
        returned: number;
        mrp: string;
        price_quantity: number;
        discount_percent: string;
        gst_rate: string;
        taxable: string;
        tax: string;
        total: string;
    }[];
    /** What the customer still owes on it. Below zero, it may be refunded. */
    open: string;
    returns: {
        id: number;
        number: string;
        reason: string;
        total: string;
        refunded: string;
        posted_by: string;
        created_at: string;
        items: { sale_item_id: number; quantity: number; taxable: string; tax: string; total: string }[];
    }[];
    payments: { id: number; direction: 'in' | 'out'; mode: PaymentMode; amount: string; tendered: string | null; reference: string | null }[];
}

export interface CashShift {
    id: number;
    user_id: number;
    user: string;
    /** `closed` was counted with a difference that someone else must accept. */
    status: 'open' | 'closed' | 'approved';
    opening_cash: string;
    expected_cash: string | null;
    counted_cash: string | null;
    notes: string | null;
    opened_at: string;
    closed_at: string | null;
}

export interface RecallSummary {
    id: number;
    status: 'open' | 'completed' | 'withdrawn';
    medicine: string;
    base_unit: string;
    batch_no: string;
    notice: string | null;
    reason: string;
    outcome: string | null;
    opened_by: string;
    closed_by: string | null;
    created_at: string;
}

/** How the organization presents itself. A sale keeps the one of its day. */
export interface Company {
    name: string;
    legal_name: string | null;
    address: string | null;
    phone: string | null;
    email: string | null;
    website: string | null;
    gstin: string | null;
    pan: string | null;
    registration_number: string | null;
    invoice_note: string | null;
    logo_id: number | null;
}

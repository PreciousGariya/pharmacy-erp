<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import CustomerPicker from '@/components/CustomerPicker.vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SalePaper from '@/components/SalePaper.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { ApiError, api, newKey } from '@/lib/api';
import { formatDate, formatTime, money, optional, packName, paise, rupeesOf } from '@/lib/format';
import { printPaper, usePaper } from '@/lib/paper';
import { useRequest } from '@/lib/request';
import type { CartItem, CashShift, Customer, Medicine, OnlineOrder, PaymentMode, Prescription, Quote, Sale, Unit } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Entry {
    medicine: Medicine;
    unit_id: number;
    quantity: string | number;
    discount_percent: string;
}

interface Hold {
    id: number;
    label: string;
    items: { items: CartItem[]; prescription_id: number | null; customer_id: number | null };
    expires_at: string;
}

const route = useRoute();
const router = useRouter();
const session = useSession();
const zone = session.context!.tenant.timezone;
const picker = ref<HTMLElement>();
const cart = ref<Entry[]>([]);
const quote = ref<Quote>();
const pricing = useRequest();
const checkout = useRequest();
const sold = ref<Sale>();
const paper = usePaper();
const printSold = () => sold.value && printPaper(`Invoice ${sold.value.number}`);
const customer = reactive({ name: '', phone: '' });
const account = ref<Customer>();
/** Whether the user can take cash: it needs an open shift. */
const drawer = ref(true);
const holdId = ref<number | null>(null);
/** The accepted online order in the cart. Its stock is already kept. */
const onlineOrder = ref<OnlineOrder>();
const prescriptionId = ref(0);
const prescriptions = ref<Prescription[]>([]);
/** `account` leaves the amount for the customer to pay later. */
const blankPayment = () => ({ mode: 'cash' as PaymentMode | 'account', amount: '', tendered: '', reference: '' });
const payments = ref([blankPayment()]);
let key = newKey();

const focusSearch = () => picker.value?.querySelector('input')?.focus();
/** Wholesale sells whole packs, also those that aren’t sold over the counter. */
const saleable = (medicine: Medicine) =>
    medicine.units.filter((unit) => (account.value?.kind === 'wholesale' ? unit.quantity > 1 : unit.saleable));

function add(medicine: Medicine, scanned?: Unit) {
    sold.value = undefined;
    const packs = saleable(medicine);
    const unit = packs.find(({ id }) => id === scanned?.id) ?? packs.at(-1) ?? medicine.units[0]!;
    const same = cart.value.find((entry) => entry.medicine.id === medicine.id && entry.unit_id === unit.id);
    if (same) {
        same.quantity = Number(same.quantity) + 1;
    } else {
        cart.value.push({ medicine, unit_id: unit.id, quantity: 1, discount_percent: '' });
    }
}

const items = computed<CartItem[]>(() =>
    cart.value.map((entry) => ({
        medicine_id: entry.medicine.id,
        unit_id: entry.unit_id,
        quantity: Number(entry.quantity),
        discount_percent: optional(entry.discount_percent),
    })),
);
const request = computed(() => ({
    items: items.value,
    hold_id: holdId.value,
    prescription_id: prescriptionId.value || null,
    customer_id: account.value?.id ?? null,
    online_order_id: onlineOrder.value?.id ?? null,
}));

// The server prices the cart after each change. The latest answer wins, whatever order they arrive in...
let latest = 0;
let timer = 0;
watch(
    () => JSON.stringify(request.value),
    () => {
        clearTimeout(timer);
        const ticket = ++latest;
        quote.value = undefined;
        if (!items.value.length || items.value.some((item) => !(item.quantity >= 1))) {
            return;
        }
        timer = window.setTimeout(async () => {
            const asked = request.value;
            pricing.busy.value = false;
            let answer: Quote | undefined;
            await pricing.run(async () => {
                answer = (await api<{ data: Quote }>('POST', '/sales/quote', asked)).data;
            });
            if (ticket === latest) {
                quote.value = answer;
            }
        }, 120);
    },
);

const needsPrescription = computed(() => quote.value?.lines.some((line) => line.needs_prescription) ?? false);
watch(needsPrescription, async (needed) => {
    if (needed && session.here('prescriptions.view') && !prescriptions.value.length) {
        await loadPrescriptions();
    }
});

const loadPrescriptions = () =>
    checkout.run(async () => {
        prescriptions.value = (
            await api<{ data: Prescription[] }>('GET', '/prescriptions?status=verified')
        ).data;
    });

const total = computed(() => (quote.value ? paise(quote.value.total) : NaN));
/** What each payment comes to: an empty amount takes what the others leave. */
const amounts = computed(() => {
    const typed = payments.value.map((payment) => (payment.amount.trim() ? paise(payment.amount) : null));
    const rest = total.value - typed.reduce<number>((sum, amount) => sum + (amount ?? 0), 0);

    return typed.map((amount) => amount ?? rest);
});
watch(account, (customer) => {
    for (const entry of cart.value) {
        const packs = saleable(entry.medicine);
        if (!packs.some((unit) => unit.id === entry.unit_id)) {
            entry.unit_id = packs.at(-1)?.id ?? entry.unit_id;
        }
    }
    for (const payment of payments.value) {
        if (!customer && payment.mode === 'account') {
            payment.mode = 'cash';
        }
    }
});
const findCustomer = async (id: number) => (await api<{ data: Customer[] }>('GET', `/customers?id=${id}`)).data[0];
const billing = useRequest();
// The hospital charges its inpatients itself...
watch(
    () => (quote.value?.encounter?.kind === 'ipd' ? quote.value.encounter.customer_id : undefined),
    async (hospital) => {
        if (hospital && account.value?.id !== hospital) {
            await billing.run(async () => {
                account.value = await findCustomer(hospital);
                payments.value = [{ ...blankPayment(), mode: 'account' }];
            });
        }
    },
);
const change = computed(() =>
    payments.value.reduce(
        (sum, payment, index) =>
            payment.mode === 'cash' && payment.tendered.trim()
                ? sum + paise(payment.tendered) - amounts.value[index]!
                : sum,
        0,
    ),
);
const ready = computed(
    () =>
        !!quote.value &&
        (!!account.value || payments.value.every((payment) => payment.mode !== 'account')) &&
        quote.value.lines.every((line) => !line.problem) &&
        amounts.value.every((amount) => amount > 0) &&
        amounts.value.reduce((sum, amount) => sum + amount, 0) === total.value &&
        !(change.value < 0),
);

const locked = ref(false);
/** Runs work that replaces the cart when it ends. Nobody can type or scan meanwhile, because that would be lost. */
async function lock(work: () => Promise<unknown>) {
    const focused = document.activeElement as HTMLElement | null;
    locked.value = true;
    try {
        return await checkout.run(work);
    } finally {
        locked.value = false;
        await nextTick();
        focused?.focus();
    }
}

function clear() {
    cart.value = [];
    payments.value = [blankPayment()];
    Object.assign(customer, { name: '', phone: '' });
    account.value = undefined;
    holdId.value = null;
    onlineOrder.value = undefined;
    prescriptionId.value = 0;
    checkout.error.value = '';
    key = newKey();
    void nextTick(focusSearch);
}

async function pay() {
    if (!ready.value || locked.value) {
        return;
    }
    const body = {
        ...request.value,
        customer_name: optional(customer.name),
        customer_phone: optional(customer.phone),
        expected_total: quote.value!.total,
        payments: payments.value.flatMap((payment, index) =>
            payment.mode === 'account'
                ? []
                : [
                      {
                          mode: payment.mode,
                          amount: rupeesOf(amounts.value[index]!),
                          tendered: payment.mode === 'cash' ? optional(payment.tendered) : null,
                          reference: payment.mode === 'cash' ? null : optional(payment.reference),
                      },
                  ],
        ),
    };
    let sale: Sale | undefined;
    if (
        await lock(async () => {
            sale = (await api<{ data: Sale }>('POST', '/sales', body, key)).data;
        })
    ) {
        clear();
        sold.value = sale;
        await loadHolds();
    }
}

const loadDrawer = () =>
    checkout.run(async () => {
        const { data } = await api<{ data: CashShift[] }>('GET', '/cash-shifts');
        drawer.value = data.some((shift) => shift.status === 'open' && shift.user_id === session.me!.user.id);
    });

const holds = ref<Hold[]>([]);
const holding = ref(false);
const hold = useRequest();
const label = ref('');
let holdKey = '';
const loadHolds = () =>
    hold.run(async () => {
        holds.value = (await api<{ data: Hold[] }>('GET', '/held-sales')).data;
    });

function startHold() {
    if (!cart.value.length || onlineOrder.value) {
        return;
    }
    holdKey = newKey();
    label.value = customer.name;
    hold.error.value = '';
    holding.value = true;
}

async function submitHold() {
    if (await hold.run(() => api('POST', '/held-sales', { ...request.value, label: label.value }, holdKey))) {
        holding.value = false;
        clear();
        await loadHolds();
    }
}

async function resume(held: Hold) {
    let medicines: { data: Medicine }[] = [];
    let buyer: Customer | undefined;
    if (
        await lock(async () => {
            medicines = await Promise.all(
                held.items.items.map((item) => api<{ data: Medicine }>('GET', `/medicines/${item.medicine_id}`)),
            );
            if (held.items.customer_id) {
                buyer = await findCustomer(held.items.customer_id);
            }
        })
    ) {
        clear();
        account.value = buyer;
        holdId.value = held.id;
        prescriptionId.value = held.items.prescription_id ?? 0;
        customer.name = held.label;
        cart.value = held.items.items.map((item, index) => ({
            medicine: medicines[index]!.data,
            unit_id: item.unit_id,
            quantity: item.quantity,
            discount_percent: item.discount_percent ?? '',
        }));
    }
}

/** Fills the cart with what is left of a verified prescription. */
async function loadOrder(number: string) {
    await lock(async () => {
        const query = `/prescriptions?status=verified&search=${encodeURIComponent(number)}`;
        const { data } = await api<{ data: Prescription[] }>('GET', query);
        const order = data.find((item) => item.number === number);
        if (!order) {
            throw new ApiError(404, 'not_found', `${number} isn’t a verified prescription of this branch.`);
        }
        const open = order.items.filter((item) => item.dispensed < item.quantity);
        const medicines = await Promise.all(
            open.map((item) => api<{ data: Medicine }>('GET', `/medicines/${item.medicine_id}`)),
        );
        prescriptions.value = data;
        prescriptionId.value = order.id;
        customer.name = order.patient_name;
        cart.value = open.map((item, index) => {
            const medicine = medicines[index]!.data;
            const left = item.quantity - item.dispensed;
            const packs = saleable(medicine);
            // The largest pack that fits evenly, or else the smallest one...
            const unit = packs.findLast(({ quantity }) => left % quantity === 0) ?? packs[0] ?? medicine.units[0]!;
            const quantity = Math.max(1, Math.floor(left / unit.quantity));

            return { medicine, unit_id: unit.id, quantity, discount_percent: '' };
        });
    });
    await router.replace({ query: {} });
}

/** Fills the cart with an online order that waits to be collected. */
async function loadOnline(id: number) {
    await lock(async () => {
        const { data } = await api<{ data: OnlineOrder[] }>('GET', `/online-orders?waiting=true&before=${id + 1}`);
        const order = data[0];
        if (order?.id !== id || order.status !== 'accepted') {
            throw new ApiError(404, 'not_found', 'This online order isn’t waiting to be collected.');
        }
        const medicines = await Promise.all(
            order.items.map((item) => api<{ data: Medicine }>('GET', `/medicines/${item.medicine_id}`)),
        );
        onlineOrder.value = order;
        Object.assign(customer, { name: order.name, phone: order.phone });
        cart.value = order.items.map(({ unit_id, quantity }, index) => ({
            medicine: medicines[index]!.data,
            unit_id,
            quantity,
            discount_percent: '',
        }));
    });
    await router.replace({ query: {} });
}

async function dropHold(held: Hold) {
    if (await hold.run(() => api('DELETE', `/held-sales/${held.id}`))) {
        if (holdId.value === held.id) {
            holdId.value = null;
        }
        await loadHolds();
    }
}

function shortcut(event: KeyboardEvent) {
    const actions: Record<string, () => unknown> = { F2: focusSearch, F4: printSold, F8: startHold, F9: pay };
    const action = actions[event.key];
    if (action && !holding.value && !locked.value && !event.repeat) {
        event.preventDefault();
        void action();
    }
}

onMounted(async () => {
    window.addEventListener('keydown', shortcut);
    await Promise.all([loadHolds(), session.here('payments.collect') && loadDrawer()]);
    if (typeof route.query.order === 'string') {
        await loadOrder(route.query.order);
    } else if (Number(route.query.online)) {
        await loadOnline(Number(route.query.online));
    }
    focusSearch();
});
onBeforeUnmount(() => {
    window.removeEventListener('keydown', shortcut);
    clearTimeout(timer);
});
</script>

<template>
    <PageHeader title="Point of sale" description="F2 search, F4 print the last receipt, F8 hold, F9 take payment." />
    <div v-if="sold" role="status" class="mb-4 rounded-md border border-primary bg-card p-3">
        Sold <strong>{{ sold.number }}</strong> for {{ money(sold.total) }}.
        <template v-for="payment in sold.payments" :key="payment.id">
            <strong v-if="payment.tendered"> Change {{ money(rupeesOf(paise(payment.tendered) - paise(payment.amount))) }}.</strong>
        </template>
        {{ ' ' }}
        <RouterLink :to="`/sales/${sold.id}`" class="underline underline-offset-4">Receipt</RouterLink>
        <Button variant="outline" size="sm" class="ml-3" aria-keyshortcuts="F4" @click="printSold">Print</Button>
    </div>
    <!-- Out of sight but laid out, as its height sets the length of the paper... -->
    <SalePaper v-if="sold" :sale="sold" :paper="paper" class="absolute right-full print:static" inert aria-hidden="true" />
    <p v-if="!drawer" class="mb-4 rounded-md border bg-card p-3 text-sm">
        You can’t take cash yet.
        <RouterLink to="/cash-shifts" class="underline underline-offset-4">Open your cash shift</RouterLink>
    </p>
    <fieldset :disabled="locked" class="grid min-w-0 gap-4 lg:grid-cols-[1fr_22rem]">
        <section aria-label="Cart" class="grid content-start gap-4">
            <div ref="picker"><MedicinePicker label="Scan or search" @select="add" /></div>
            <ErrorNote :message="pricing.error.value" />
            <p v-if="!cart.length" class="panel p-6 text-center text-muted-foreground">The cart is empty.</p>
            <ul v-else class="divide-y panel">
                <li v-for="(entry, index) in cart" :key="`${entry.medicine.id}-${index}`" class="p-3">
                    <fieldset class="grid gap-3 sm:grid-cols-[1fr_9rem_5rem_6rem_6rem_auto] sm:items-end">
                        <legend class="contents">
                            <span class="self-center font-medium">
                                {{ entry.medicine.name }}
                                <span v-if="quote?.lines[index]" class="block text-xs font-normal text-muted-foreground">
                                    {{ quote.lines[index].available }} {{ quote.lines[index].base_unit }} in stock
                                </span>
                            </span>
                        </legend>
                        <SelectField
                            v-model="entry.unit_id"
                            label="Pack"
                            :options="saleable(entry.medicine).map((unit) => ({ value: unit.id, label: packName(unit) }))"
                        />
                        <FormField v-model="entry.quantity" label="Quantity" type="number" min="1" max="100000" />
                        <FormField v-model="entry.discount_percent" label="Discount (%)" inputmode="decimal" />
                        <p class="self-center text-right font-medium tabular-nums">
                            {{ quote?.lines[index] ? money(quote.lines[index].total) : '…' }}
                        </p>
                        <Button type="button" variant="ghost" size="sm" :aria-label="`Remove ${entry.medicine.name}`" @click="cart.splice(index, 1)">
                            Remove
                        </Button>
                    </fieldset>
                    <template v-if="quote?.lines[index]">
                        <p v-if="quote.lines[index].problem" role="alert" class="mt-2 text-sm text-destructive">
                            {{ quote.lines[index].problem }}
                        </p>
                        <p v-else class="mt-2 text-sm text-muted-foreground">
                            <template v-for="part in quote.lines[index].parts" :key="part.batch_id">
                                {{ part.quantity }} from batch {{ part.batch_no }}, expires {{ formatDate(part.expires_on) }}.{{ ' ' }}
                            </template>
                        </p>
                    </template>
                </li>
            </ul>
            <section v-if="holds.length" aria-labelledby="held-title">
                <h2 id="held-title" class="mb-2 font-medium">On hold</h2>
                <ul class="divide-y panel">
                    <li v-for="held in holds" :key="held.id" class="flex items-center gap-2 p-3 text-sm">
                        <span class="grow">{{ held.label }}, until {{ formatTime(held.expires_at, zone) }}</span>
                        <Button size="sm" variant="outline" :aria-label="`Resume ${held.label}`" :disabled="holdId === held.id" @click="resume(held)">
                            Resume
                        </Button>
                        <Button size="sm" variant="ghost" :aria-label="`Drop ${held.label}`" @click="dropHold(held)">Drop</Button>
                    </li>
                </ul>
            </section>
        </section>

        <form class="grid content-start gap-4 panel p-4" aria-label="Payment" @submit.prevent="pay">
            <dl class="grid grid-cols-2 gap-1 text-sm tabular-nums [&>dd]:text-right">
                <dt>Discount</dt>
                <dd>{{ money(quote?.discount) }}</dd>
                <dt>GST included</dt>
                <dd>{{ money(quote?.tax) }}</dd>
                <dt class="text-xl font-semibold">Total</dt>
                <dd class="text-xl font-semibold">{{ money(quote?.total) }}</dd>
            </dl>
            <SelectField
                v-if="(needsPrescription || prescriptionId) && session.here('prescriptions.view')"
                v-model="prescriptionId"
                label="Verified prescription"
                :options="[{ value: 0, label: 'Choose…' }, ...prescriptions.map((item) => ({ value: item.id, label: `${item.number}, ${item.patient_name}` }))]"
            />
            <p v-if="onlineOrder" class="rounded-md border p-3 text-sm">Online order {{ onlineOrder.number }}. Its stock is kept until {{ formatTime(onlineOrder.expires_at, zone) }}.</p>
            <p v-if="quote?.encounter" class="rounded-md border p-3 text-sm">
                {{
                    quote.encounter.kind === 'ipd'
                        ? `An inpatient of ${quote.encounter.hospital}: the hospital charges for this.`
                        : `An outpatient of ${quote.encounter.hospital}: take payment, or choose its account.`
                }}
            </p>
            <CustomerPicker v-model="account" />
            <template v-if="!account">
                <FormField v-model="customer.name" label="Customer name" maxlength="255" autocomplete="off" />
                <FormField v-model="customer.phone" label="Customer phone" type="tel" maxlength="30" autocomplete="off" />
            </template>
            <fieldset v-for="(payment, index) in payments" :key="index" class="grid gap-3 rounded-md border p-3">
                <legend class="px-1 text-sm font-medium">Payment {{ payments.length > 1 ? index + 1 : '' }}</legend>
                <SelectField
                    v-model="payment.mode"
                    label="Paid by"
                    :options="[
                        { value: 'cash', label: 'Cash' },
                        { value: 'upi', label: 'UPI, seen as paid' },
                        { value: 'card', label: 'Card, approved' },
                        ...(account ? [{ value: 'account' as const, label: 'Later, on their account' }] : []),
                    ]"
                />
                <FormField
                    v-if="payments.length > 1"
                    v-model="payment.amount"
                    label="Amount"
                    inputmode="decimal"
                    :placeholder="Number.isNaN(amounts[index]) ? '' : rupeesOf(amounts[index]!)"
                />
                <FormField v-if="payment.mode === 'cash'" v-model="payment.tendered" label="Cash received" inputmode="decimal" autocomplete="off" />
                <FormField v-else-if="payment.mode !== 'account'" v-model="payment.reference" label="Reference" maxlength="100" required autocomplete="off" />
                <Button v-if="payments.length > 1" type="button" variant="ghost" size="sm" @click="payments.splice(index, 1)">
                    Remove payment {{ index + 1 }}
                </Button>
            </fieldset>
            <p v-if="change > 0" class="text-lg font-semibold" aria-live="polite">Change {{ money(rupeesOf(change)) }}</p>
            <ErrorNote :message="checkout.error.value || billing.error.value" />
            <div class="grid gap-2">
                <Button type="submit" size="lg" :disabled="!ready || checkout.busy.value" aria-keyshortcuts="F9">
                    Take {{ quote ? money(quote.total) : 'payment' }}
                </Button>
                <div class="flex gap-2">
                    <Button type="button" variant="outline" class="grow" @click="payments.push(blankPayment())">Split payment</Button>
                    <Button type="button" variant="outline" class="grow" :disabled="!cart.length || !!onlineOrder" aria-keyshortcuts="F8" @click="startHold">Hold</Button>
                    <Button type="button" variant="ghost" :disabled="!cart.length" @click="clear">Clear</Button>
                </div>
            </div>
        </form>
    </fieldset>

    <ModalForm
        v-model:open="holding"
        title="Hold this cart"
        description="Its stock is kept for 30 minutes. Prices aren’t fixed."
        :error="hold.error.value"
        :busy="hold.busy.value"
        submit-label="Hold"
        @submit="submitHold"
    >
        <FormField v-model="label" label="Name or token" maxlength="100" required />
    </ModalForm>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import { useRoute } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import TenderFields from '@/components/TenderFields.vue';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { formatDate, formatTime, modes, money, paise, rupeesOf, tenderOf, words } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Sale, TenderForm } from '@/lib/types';
import { useSession } from '@/stores/session';

const route = useRoute();
const session = useSession();
const zone = session.context!.tenant.timezone;
const { busy, error, run } = useRequest();
const sale = ref<Sale>();
const load = () =>
    run(async () => {
        sale.value = (await api<{ data: Sale }>('GET', `/sales/${route.params.id}`)).data;
    });
onMounted(load);

const company = computed(() => sale.value?.seller.company);
const contact = computed(() => [company.value?.phone, company.value?.email, company.value?.website].filter(Boolean).join(', '));

/** What each GST rate comes to. */
const rates = computed(() => {
    const sums = new Map<string, { taxable: number; tax: number }>();
    for (const item of sale.value?.items ?? []) {
        const sum = sums.get(item.gst_rate) ?? { taxable: 0, tax: 0 };
        sums.set(item.gst_rate, { taxable: sum.taxable + paise(item.taxable), tax: sum.tax + paise(item.tax) });
    }

    return [...sums].map(([rate, sum]) => ({ rate, ...sum }));
});

const open = ref(false);
const giveBack = useRequest();
const form = reactive({ item_id: 0, quantity: '', bucket: 'quarantine' as 'quarantine' | 'damaged', reason: '' });
const returnable = computed(() => sale.value?.items.filter((item) => item.returned < item.quantity) ?? []);
let key = '';

function start() {
    key = newKey();
    giveBack.error.value = '';
    const item = returnable.value[0]!;
    Object.assign(form, { item_id: item.id, quantity: '', bucket: 'quarantine', reason: '' });
    open.value = true;
}

async function submit() {
    const body = {
        reason: form.reason,
        lines: [{ sale_item_id: form.item_id, quantity: Number(form.quantity), bucket: form.bucket }],
    };
    if (await giveBack.run(() => api('POST', `/sales/${sale.value!.id}/returns`, body, key))) {
        open.value = false;
        await load();
    }
}

const refunding = ref<Sale['returns'][number]>();
const refundOpen = ref(false);
const refund = useRequest();
const tender = ref<TenderForm>({ mode: 'cash', amount: '', reference: '' });
/** What a return may still give back, in paise: never more than was paid. */
const refundable = (item: Sale['returns'][number]) =>
    Math.max(0, Math.min(paise(item.total) - paise(item.refunded), Math.round(-Number(sale.value!.open) * 100)));

function startRefund(item: Sale['returns'][number]) {
    key = newKey();
    refund.error.value = '';
    refunding.value = item;
    tender.value = { mode: 'cash', amount: rupeesOf(refundable(item)), reference: '' };
    refundOpen.value = true;
}

async function submitRefund() {
    const path = `/sale-returns/${refunding.value!.id}/refunds`;
    if (await refund.run(() => api('POST', path, tenderOf(tender.value), key))) {
        refundOpen.value = false;
        await load();
    }
}

const print = () => window.print();
</script>

<template>
    <div class="print:hidden">
        <PageHeader :title="sale ? `Sale ${sale.number}` : 'Sale'">
            <Button v-if="sale" variant="outline" @click="print">Print</Button>
            <Button v-if="returnable.length && session.here('sales.return')" @click="start">Take goods back</Button>
        </PageHeader>
        <ErrorNote :message="error" />
        <p v-if="busy && !sale" role="status">Loading…</p>
    </div>
    <article v-if="sale" class="max-w-md rounded-lg border bg-card p-4 text-sm print:max-w-full print:rounded-none print:border-0 print:p-0" aria-label="Receipt">
        <header class="text-center">
            <img v-if="company?.logo_id" :src="`/api/v1/company/logos/${company.logo_id}`" alt="" class="mx-auto mb-2 max-h-16 max-w-48 object-contain" />
            <h2 class="text-base font-semibold">{{ company?.name ?? session.context!.tenant.name }}</h2>
            <p v-if="company?.legal_name && company.legal_name !== company.name">{{ company.legal_name }}</p>
            <p v-if="company?.address" class="text-xs">{{ company.address }}</p>
            <p v-if="contact" class="text-xs">{{ contact }}</p>
            <p class="mt-1">{{ sale.seller.name }}</p>
            <p v-if="sale.seller.address">{{ sale.seller.address }}</p>
            <p v-if="sale.seller.phone">Phone {{ sale.seller.phone }}</p>
            <p v-if="sale.seller.gstin">GSTIN {{ sale.seller.gstin }}</p>
            <p v-if="company?.pan">PAN {{ company.pan }}</p>
            <p v-if="company?.registration_number">Company number {{ company.registration_number }}</p>
            <p v-if="sale.seller.drug_licence">Drug licence {{ sale.seller.drug_licence }}</p>
            <p class="my-2 border-y py-1 font-semibold">{{ sale.seller.live ? 'Tax invoice' : 'Trial receipt, not a tax invoice' }}</p>
        </header>
        <p>{{ sale.number }}, {{ formatTime(sale.created_at, zone) }}</p>
        <p v-if="sale.customer_name || sale.customer_phone">{{ [sale.customer_name, sale.customer_phone].filter(Boolean).join(', ') }}</p>
        <template v-if="sale.buyer">
            <p v-if="sale.buyer.address">{{ sale.buyer.address }}</p>
            <p v-if="sale.buyer.gstin">Buyer’s GSTIN {{ sale.buyer.gstin }}</p>
            <p v-if="sale.buyer.drug_licence">Buyer’s drug licence {{ sale.buyer.drug_licence }}</p>
        </template>
        <p v-if="sale.prescription_number">Prescription {{ sale.prescription_number }}</p>
        <table class="mt-2 w-full border-t">
            <thead>
                <tr class="border-b text-left">
                    <th scope="col" class="py-1 font-medium">Item</th>
                    <th scope="col" class="font-medium">Qty</th>
                    <th scope="col" class="text-right font-medium">Amount</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="item in sale.items" :key="item.id" class="border-b align-top">
                    <td class="py-1 pr-2">
                        {{ item.medicine_name }}
                        <span class="block text-xs text-muted-foreground">
                            Batch {{ item.batch_no }}, exp {{ formatDate(item.expires_on) }}, MRP {{ money(item.mrp) }} for {{ item.price_quantity }}
                            <template v-if="item.hsn_code">, HSN {{ item.hsn_code }}</template>
                            <template v-if="Number(item.discount_percent)">, less {{ Number(item.discount_percent) }}%</template>
                        </span>
                        <span v-if="item.returned" class="block text-xs">{{ item.returned }} returned</span>
                    </td>
                    <td class="py-1">{{ item.quantity }} {{ item.base_unit }}</td>
                    <td class="py-1 text-right tabular-nums">{{ money(item.total) }}</td>
                </tr>
            </tbody>
        </table>
        <dl class="mt-2 grid grid-cols-2 gap-1 tabular-nums [&>dd]:text-right">
            <template v-if="Number(sale.discount)">
                <dt>You saved</dt>
                <dd>{{ money(sale.discount) }}</dd>
            </template>
            <template v-for="rate in rates" :key="rate.rate">
                <dt>GST {{ Number(rate.rate) }}% on {{ money(rupeesOf(rate.taxable)) }}</dt>
                <dd>{{ money(rupeesOf(rate.tax)) }}</dd>
            </template>
            <dt class="text-base font-semibold">Total</dt>
            <dd class="text-base font-semibold">{{ money(sale.total) }}</dd>
            <template v-for="payment in sale.payments" :key="payment.id">
                <dt>{{ payment.direction === 'in' ? 'Paid by' : 'Refunded by' }} {{ modes[payment.mode] }}</dt>
                <dd>{{ money(payment.amount) }}</dd>
            </template>
            <template v-for="item in sale.returns" :key="item.id">
                <dt>{{ item.number }}, {{ item.reason }}</dt>
                <dd>−{{ money(item.total) }}</dd>
            </template>
            <template v-if="Number(sale.open) > 0">
                <dt class="font-medium">Still to pay<template v-if="sale.due_on"> by {{ formatDate(sale.due_on) }}</template></dt>
                <dd class="font-medium">{{ money(sale.open) }}</dd>
            </template>
        </dl>
        <p class="mt-2 text-xs text-muted-foreground">Sold by {{ sale.sold_by }}. Prices include GST.</p>
        <p v-if="company?.invoice_note" class="mt-2 whitespace-pre-line border-t pt-2 text-xs">{{ company.invoice_note }}</p>
    </article>
    <template v-if="sale && session.here('payments.refund')">
        <template v-for="item in sale.returns" :key="item.id">
            <Button v-if="refundable(item)" class="mt-4 print:hidden" @click="startRefund(item)">
                Refund {{ money(rupeesOf(refundable(item))) }} for {{ item.number }}
            </Button>
        </template>
    </template>

    <ModalForm
        v-model:open="open"
        title="Take goods back"
        description="They can’t be sold again until someone has checked them."
        :error="giveBack.error.value"
        :busy="giveBack.busy.value"
        submit-label="Take back"
        @submit="submit"
    >
        <SelectField
            v-model="form.item_id"
            label="Goods"
            :options="returnable.map((item) => ({ value: item.id, label: `${item.medicine_name} ${item.batch_no}: ${item.quantity - item.returned} ${item.base_unit}` }))"
        />
        <FormField v-model="form.quantity" label="Quantity (base units)" type="number" min="1" required />
        <SelectField
            v-model="form.bucket"
            label="State"
            :options="(['quarantine', 'damaged'] as const).map((value) => ({ value, label: words(value) }))"
        />
        <FormField v-model="form.reason" label="Reason" maxlength="500" required />
    </ModalForm>

    <ModalForm
        v-model:open="refundOpen"
        :title="`Refund ${refunding?.number}`"
        description="Cash comes from your own open shift."
        :error="refund.error.value"
        :busy="refund.busy.value"
        submit-label="Refund"
        @submit="submitRefund"
    >
        <TenderFields v-model="tender" />
    </ModalForm>
</template>

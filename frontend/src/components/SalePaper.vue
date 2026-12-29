<script setup lang="ts">
import { useElementSize, useStyleTag } from '@vueuse/core';
import { computed, ref } from 'vue';
import { formatDate, formatTime, modes, money } from '@/lib/format';
import { inWords, linesOf, papers, type Paper } from '@/lib/paper';
import type { Sale } from '@/lib/types';
import { useSession } from '@/stores/session';

/** A sale as its receipt or invoice, or one of its returns as a credit note: what is on the screen is what prints. */
const props = defineProps<{ sale: Sale; paper: Paper; returnId?: number }>();
const session = useSession();
const zone = session.context!.tenant.timezone;

const seller = computed(() => props.sale.seller);
const company = computed(() => seller.value.company);
const companyName = computed(() => company.value?.name ?? session.context!.tenant.name);
const contact = computed(() => [company.value?.phone, company.value?.email, company.value?.website].filter(Boolean).join(', '));
const credit = computed(() => props.sale.returns.find(({ id }) => id === props.returnId));
const printed = computed(() => linesOf(props.sale, credit.value?.id));
const sheet = computed(() => papers[props.paper].height !== undefined);
const name = computed(() => (credit.value ? 'Credit note' : sheet.value ? 'Invoice' : 'Receipt'));
const title = computed(() => {
    if (!seller.value.live) {
        return `Trial ${name.value.toLowerCase()}, not a tax ${credit.value ? 'document' : 'invoice'}`;
    }

    return credit.value ? 'Credit note' : 'Tax invoice';
});
const number = computed(() => credit.value?.number ?? props.sale.number);
const time = computed(() => formatTime(credit.value?.created_at ?? props.sale.created_at, zone));
const total = computed(() => credit.value?.total ?? props.sale.total);

const article = ref<HTMLElement>();
const { height } = useElementSize(article, undefined, { box: 'border-box' });
const page = computed(() => {
    const { width, height: fixed } = papers[props.paper];
    if (fixed) {
        // Numbers have only letters, digits and dashes, but quotes stay safe whatever they become...
        const label = JSON.stringify(`${number.value}, page `);
        return `@page { size: ${width}mm ${fixed}mm; margin: 10mm 10mm 14mm;
            @bottom-right { content: ${label} counter(page) " of " counter(pages); font: 8pt sans-serif; } }`;
    }

    // One page as long as the receipt, and a little more so that rounding never starts a second one...
    return `@page { size: ${width}mm ${Math.max(width, Math.ceil((height.value * 25.4) / 96) + 2)}mm; margin: 0; }`;
});
useStyleTag(page);
</script>

<template>
    <div class="paper-frame max-w-full overflow-x-auto print:overflow-visible" role="region" aria-label="Preview" tabindex="0">
        <article
            v-if="!sheet"
            ref="article"
            class="paper border bg-white py-[4mm] text-xs print:border-0"
            :class="paper === '58mm' ? 'w-[58mm] px-[5mm]' : 'w-[80mm] px-[4mm]'"
            :aria-label="name"
        >
            <header class="text-center">
                <img v-if="company?.logo_id" :src="`/api/v1/company/logos/${company.logo_id}`" alt="" class="mx-auto mb-1 h-14 max-w-full object-contain" />
                <h2 class="text-sm font-semibold">{{ companyName }}</h2>
                <p v-if="company?.legal_name && company.legal_name !== company.name">{{ company.legal_name }}</p>
                <p v-if="company?.address">{{ company.address }}</p>
                <p v-if="contact" class="break-words">{{ contact }}</p>
                <p class="mt-1">{{ seller.name }}</p>
                <p v-if="seller.address">{{ seller.address }}</p>
                <p v-if="seller.phone">Phone {{ seller.phone }}</p>
                <p v-if="seller.gstin">GSTIN {{ seller.gstin }}</p>
                <p v-if="company?.pan">PAN {{ company.pan }}</p>
                <p v-if="company?.registration_number">Company number {{ company.registration_number }}</p>
                <p v-if="seller.drug_licence">Drug licence {{ seller.drug_licence }}</p>
                <p class="my-2 border-y py-1 font-semibold">{{ title }}</p>
            </header>
            <p>{{ number }}, {{ time }}</p>
            <p v-if="credit">For {{ sale.number }} of {{ formatDate(sale.sold_on) }}: {{ credit.reason }}</p>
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
                    <tr v-for="item in printed.lines" :key="item.id" class="border-b align-top">
                        <td class="py-1 pr-2">
                            {{ item.medicine_name }}
                            <span class="block text-[0.625rem] text-muted-foreground">
                                Batch {{ item.batch_no }}, exp {{ formatDate(item.expires_on) }}, MRP {{ money(item.mrp) }} for {{ item.price_quantity }}<template v-if="item.hsn_code">, HSN {{ item.hsn_code }}</template><template v-if="Number(item.discount_percent)">, less {{ Number(item.discount_percent) }}%</template>
                            </span>
                            <span v-if="item.returned" class="block">{{ item.returned }} returned</span>
                        </td>
                        <td class="py-1 pr-1">{{ item.quantity }} {{ item.base_unit }}</td>
                        <td class="py-1 text-right tabular-nums">{{ money(item.total) }}</td>
                    </tr>
                </tbody>
            </table>
            <dl class="mt-2 grid grid-cols-[1fr_auto] gap-x-2 gap-y-1 tabular-nums [&>dd]:text-right">
                <template v-if="!credit && Number(sale.discount)">
                    <dt>You saved</dt>
                    <dd>{{ money(sale.discount) }}</dd>
                </template>
                <template v-for="rate in printed.rates" :key="rate.rate">
                    <dt>GST {{ Number(rate.rate) }}% on {{ money(rate.taxable) }}</dt>
                    <dd>{{ money(rate.tax) }}</dd>
                </template>
                <dt class="text-sm font-semibold">Total</dt>
                <dd class="text-sm font-semibold">{{ money(total) }}</dd>
                <template v-if="credit">
                    <dt>Refunded</dt>
                    <dd>{{ money(credit.refunded) }}</dd>
                </template>
                <template v-else>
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
                </template>
            </dl>
            <p class="mt-2 text-muted-foreground">{{ credit ? `Taken back by ${credit.posted_by}` : `Sold by ${sale.sold_by}` }}. Prices include GST.</p>
            <p v-if="company?.invoice_note" class="mt-2 border-t pt-2 whitespace-pre-line">{{ company.invoice_note }}</p>
        </article>

        <article v-else class="paper w-[210mm] border bg-white p-[10mm] text-xs print:w-auto print:border-0 print:p-0" :aria-label="name">
            <header class="flex items-start justify-between gap-6 border-b pb-3">
                <div class="flex min-w-0 gap-4">
                    <img v-if="company?.logo_id" :src="`/api/v1/company/logos/${company.logo_id}`" alt="" class="h-16 max-w-40 shrink-0 object-contain" />
                    <div class="min-w-0">
                        <h2 class="text-base font-semibold">{{ companyName }}</h2>
                        <p v-if="company?.legal_name && company.legal_name !== company.name">{{ company.legal_name }}</p>
                        <p v-if="company?.address">{{ company.address }}</p>
                        <p v-if="contact">{{ contact }}</p>
                        <p v-if="company?.registration_number">Company number {{ company.registration_number }}</p>
                    </div>
                </div>
                <div class="shrink-0 text-right">
                    <p class="text-base font-semibold">{{ title }}</p>
                    <p>Number <strong>{{ number }}</strong></p>
                    <p>{{ time }}</p>
                    <p v-if="credit">For {{ sale.number }} of {{ formatDate(sale.sold_on) }}</p>
                    <p v-else-if="Number(sale.open) > 0 && sale.due_on">Due by {{ formatDate(sale.due_on) }}</p>
                </div>
            </header>
            <div class="grid grid-cols-2 gap-6 py-3">
                <section>
                    <h3 class="font-semibold">Sold by</h3>
                    <p>{{ seller.name }}</p>
                    <p v-if="seller.address">{{ seller.address }}</p>
                    <p v-if="seller.phone">Phone {{ seller.phone }}</p>
                    <p v-if="seller.gstin">GSTIN {{ seller.gstin }}</p>
                    <p v-if="company?.pan">PAN {{ company.pan }}</p>
                    <p v-if="seller.drug_licence">Drug licence {{ seller.drug_licence }}</p>
                </section>
                <section>
                    <h3 class="font-semibold">Sold to</h3>
                    <p>{{ sale.customer_name ?? 'Counter customer' }}</p>
                    <p v-if="sale.buyer?.address">{{ sale.buyer.address }}</p>
                    <p v-if="sale.customer_phone">Phone {{ sale.customer_phone }}</p>
                    <p v-if="sale.buyer?.gstin">Buyer’s GSTIN {{ sale.buyer.gstin }}</p>
                    <p v-if="sale.buyer?.drug_licence">Buyer’s drug licence {{ sale.buyer.drug_licence }}</p>
                    <p v-if="sale.prescription_number">Prescription {{ sale.prescription_number }}</p>
                </section>
            </div>
            <p v-if="credit" class="pb-3">Reason: {{ credit.reason }}</p>
            <!-- The headings repeat on each page, and no line is cut in two... -->
            <table class="w-full border text-[0.6875rem] tabular-nums [&_td]:border [&_td]:px-1.5 [&_td]:py-1 [&_th]:border [&_th]:px-1.5 [&_th]:py-1 [&_th]:font-medium [&_tr]:break-inside-avoid">
                <thead>
                    <tr class="text-left">
                        <th scope="col">No.</th>
                        <th scope="col">Item</th>
                        <th scope="col">HSN</th>
                        <th scope="col">Batch</th>
                        <th scope="col">Expiry</th>
                        <th scope="col" class="text-right">Qty</th>
                        <th scope="col" class="text-right">MRP</th>
                        <th scope="col" class="text-right">Less</th>
                        <th scope="col" class="text-right">Taxable</th>
                        <th scope="col" class="text-right">GST</th>
                        <th scope="col" class="text-right">Amount</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="(item, index) in printed.lines" :key="item.id" class="align-top">
                        <td>{{ index + 1 }}</td>
                        <td>
                            {{ item.medicine_name }}
                            <span v-if="item.returned" class="block">{{ item.returned }} returned</span>
                        </td>
                        <td>{{ item.hsn_code ?? '—' }}</td>
                        <td>{{ item.batch_no }}</td>
                        <td class="whitespace-nowrap">{{ formatDate(item.expires_on) }}</td>
                        <td class="text-right">{{ item.quantity }} {{ item.base_unit }}</td>
                        <td class="text-right">{{ money(item.mrp) }} for {{ item.price_quantity }}</td>
                        <td class="text-right">{{ Number(item.discount_percent) }}%</td>
                        <td class="text-right">{{ money(item.taxable) }}</td>
                        <td class="text-right">{{ money(item.tax) }}<span class="block">{{ Number(item.gst_rate) }}%</span></td>
                        <td class="text-right">{{ money(item.total) }}</td>
                    </tr>
                </tbody>
            </table>
            <div class="mt-3 grid break-inside-avoid grid-cols-[1fr_18rem] gap-6">
                <div>
                    <table class="w-full tabular-nums [&_td]:py-0.5 [&_th]:py-0.5 [&_th]:font-medium">
                        <thead>
                            <tr class="border-b text-left">
                                <th scope="col">GST rate</th>
                                <th scope="col" class="text-right">Taxable</th>
                                <th scope="col" class="text-right">GST</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="rate in printed.rates" :key="rate.rate">
                                <td>{{ Number(rate.rate) }}%</td>
                                <td class="text-right">{{ money(rate.taxable) }}</td>
                                <td class="text-right">{{ money(rate.tax) }}</td>
                            </tr>
                        </tbody>
                    </table>
                    <p class="mt-3">{{ inWords(total) }}</p>
                    <p class="text-muted-foreground">Prices include GST.</p>
                </div>
                <dl class="grid grid-cols-[1fr_auto] content-start gap-x-4 gap-y-1 tabular-nums [&>dd]:text-right">
                    <template v-if="!credit && Number(sale.discount)">
                        <dt>You saved</dt>
                        <dd>{{ money(sale.discount) }}</dd>
                    </template>
                    <dt class="border-y py-1 text-sm font-semibold">Total</dt>
                    <dd class="border-y py-1 text-sm font-semibold">{{ money(total) }}</dd>
                    <template v-if="credit">
                        <dt>Refunded</dt>
                        <dd>{{ money(credit.refunded) }}</dd>
                    </template>
                    <template v-else>
                        <template v-for="payment in sale.payments" :key="payment.id">
                            <dt>
                                {{ payment.direction === 'in' ? 'Paid by' : 'Refunded by' }} {{ modes[payment.mode] }}
                                <template v-if="payment.reference">({{ payment.reference }})</template>
                            </dt>
                            <dd>{{ money(payment.amount) }}</dd>
                        </template>
                        <template v-for="item in sale.returns" :key="item.id">
                            <dt>Credit note {{ item.number }}</dt>
                            <dd>−{{ money(item.total) }}</dd>
                        </template>
                        <template v-if="Number(sale.open) > 0">
                            <dt class="font-semibold">Still to pay</dt>
                            <dd class="font-semibold">{{ money(sale.open) }}</dd>
                        </template>
                    </template>
                </dl>
            </div>
            <footer class="mt-4 grid break-inside-avoid grid-cols-[1fr_18rem] items-end gap-6">
                <div>
                    <p v-if="company?.invoice_note" class="whitespace-pre-line">{{ company.invoice_note }}</p>
                    <p class="mt-1 text-muted-foreground">{{ credit ? `Taken back by ${credit.posted_by}` : `Sold by ${sale.sold_by}` }}</p>
                </div>
                <p class="text-center">For {{ company?.legal_name ?? companyName }}<span class="mt-10 block border-t pt-1">Signature</span></p>
            </footer>
        </article>
    </div>
</template>

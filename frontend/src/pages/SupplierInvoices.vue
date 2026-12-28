<script setup lang="ts">
import { onMounted, reactive, ref, watch } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SupplierSelect from '@/components/SupplierSelect.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { formatDate, formatTime, money, optional } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { GoodsReceipt } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Invoice {
    id: number;
    supplier: string;
    invoice_no: string;
    invoiced_on: string;
    due_on: string;
    taxable: string;
    tax: string;
    total: string;
}

interface Return {
    id: number;
    number: string;
    supplier: string;
    receipt_number: string;
    reason: string;
    total: string;
    created_at: string;
}

const session = useSession();
const invoices = useList<Invoice>(() => '/purchase-invoices');
const returns = useList<Return>(() => '/purchase-returns');
const save = useRequest();
const { fields } = save;
const open = ref(false);
const receipts = ref<GoodsReceipt[]>([]);
const form = reactive({
    supplier_id: 0,
    invoice_no: '',
    invoiced_on: '',
    total: '',
    receipt_ids: [] as number[],
    notes: '',
});

onMounted(() => Promise.all([invoices.load(), returns.load()]));

function start() {
    save.error.value = '';
    fields.value = {};
    receipts.value = [];
    Object.assign(form, { supplier_id: 0, invoice_no: '', invoiced_on: '', total: '', receipt_ids: [], notes: '' });
    open.value = true;
}

watch(
    () => form.supplier_id,
    async (supplier) => {
        form.receipt_ids = [];
        receipts.value = [];
        if (supplier) {
            await save.run(async () => {
                const { data } = await api<{ data: GoodsReceipt[] }>(
                    'GET',
                    `/goods-receipts?uninvoiced=true&supplier_id=${supplier}`,
                );
                receipts.value = data;
            });
        }
    },
);

async function submit() {
    if (await save.run(() => api('POST', '/purchase-invoices', { ...form, notes: optional(form.notes) }))) {
        open.value = false;
        await invoices.load();
    }
}
</script>

<template>
    <PageHeader title="Supplier invoices" description="Each invoice is matched with the goods it charges for.">
        <Button v-if="session.here('purchase.create')" @click="start">Enter invoice</Button>
    </PageHeader>
    <ListState
        :items="invoices.items.value"
        :busy="invoices.busy.value"
        :error="invoices.error.value"
        :next="invoices.next.value"
        empty="No invoices yet."
        @more="invoices.more"
    >
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Invoice</TableHead>
                    <TableHead>Supplier</TableHead>
                    <TableHead>Date</TableHead>
                    <TableHead>Due</TableHead>
                    <TableHead class="text-right">Taxable</TableHead>
                    <TableHead class="text-right">GST</TableHead>
                    <TableHead class="text-right">Total</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="invoice in invoices.items.value" :key="invoice.id">
                    <TableCell class="font-medium">{{ invoice.invoice_no }}</TableCell>
                    <TableCell>{{ invoice.supplier }}</TableCell>
                    <TableCell>{{ formatDate(invoice.invoiced_on) }}</TableCell>
                    <TableCell>{{ formatDate(invoice.due_on) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(invoice.taxable) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(invoice.tax) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(invoice.total) }}</TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <h2 class="mb-3 mt-8 text-lg font-semibold">Goods sent back</h2>
    <ListState
        :items="returns.items.value"
        :busy="returns.busy.value"
        :error="returns.error.value"
        :next="returns.next.value"
        empty="Nothing sent back."
        @more="returns.more"
    >
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Number</TableHead>
                    <TableHead>Supplier</TableHead>
                    <TableHead>Receipt</TableHead>
                    <TableHead>Reason</TableHead>
                    <TableHead>Time</TableHead>
                    <TableHead class="text-right">Credit</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="item in returns.items.value" :key="item.id">
                    <TableCell class="font-medium">{{ item.number }}</TableCell>
                    <TableCell>{{ item.supplier }}</TableCell>
                    <TableCell>{{ item.receipt_number }}</TableCell>
                    <TableCell class="whitespace-normal">{{ item.reason }}</TableCell>
                    <TableCell>{{ formatTime(item.created_at, session.context!.tenant.timezone) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(item.total) }}</TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        title="Enter supplier invoice"
        description="Copy the number, date and total from the paper."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <SupplierSelect v-model="form.supplier_id" :errors="fields.supplier_id" />
        <fieldset v-if="form.supplier_id" class="grid gap-1.5 text-sm">
            <legend class="mb-1 font-medium">Goods it charges for</legend>
            <label v-for="receipt in receipts" :key="receipt.id" class="flex items-center gap-2">
                <input v-model="form.receipt_ids" type="checkbox" :value="receipt.id" class="accent-primary" />
                {{ receipt.number }}: {{ money(receipt.taxable) }} + {{ money(receipt.tax) }} GST
            </label>
            <p v-if="!receipts.length && !save.busy.value" class="text-muted-foreground">
                No posted receipts of this supplier are waiting for an invoice.
            </p>
        </fieldset>
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.invoice_no" label="Invoice number" maxlength="50" required :errors="fields.invoice_no" />
            <FormField v-model="form.invoiced_on" label="Invoice date" type="date" required :errors="fields.invoiced_on" />
        </div>
        <FormField v-model="form.total" label="Total with GST" inputmode="decimal" required :errors="fields.total" />
        <FormField v-model="form.notes" label="Why it differs from the goods" maxlength="500" hint="Only for an approver, when it does." />
    </ModalForm>
</template>

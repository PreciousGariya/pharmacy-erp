<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { formatTime, modes, money, paise, rupeesOf, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { OpenDocument, PaymentMode } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Payment {
    id: number;
    direction: 'in' | 'out';
    mode: PaymentMode;
    status: 'pending' | 'captured' | 'failed';
    amount: string;
    allocated: string;
    customer_id: number | null;
    supplier_id: number | null;
    party: string | null;
    reference: string | null;
    mismatch: boolean;
    created_at: string;
}

const session = useSession();
const list = useList<Payment>(() => '/payments');
const { items, next, busy, error } = list;
onMounted(list.load);

/** What a payment could still settle, in paise. */
const left = (payment: Payment) =>
    payment.status === 'captured' && payment[payment.direction === 'in' ? 'customer_id' : 'supplier_id']
        ? paise(payment.amount) - paise(payment.allocated)
        : 0;

const open = ref(false);
const save = useRequest();
const using = ref<Payment>();
const documents = ref<OpenDocument[]>([]);
const documentId = ref(0);
const amount = ref('');
const chosen = computed(() => documents.value.find((document) => document.id === documentId.value));
let key = '';

async function start(payment: Payment) {
    key = newKey();
    using.value = payment;
    documentId.value = 0;
    amount.value = '';
    documents.value = [];
    open.value = true;
    const party = payment.customer_id ? `customer_id=${payment.customer_id}` : `supplier_id=${payment.supplier_id}`;
    await save.run(async () => {
        documents.value = (await api<{ data: OpenDocument[] }>('GET', `/open-documents?${party}`)).data;
    });
}

function propose() {
    amount.value = chosen.value ? rupeesOf(Math.min(left(using.value!), paise(chosen.value.open))) : '';
}

async function submit() {
    const body = {
        document: using.value!.customer_id ? 'sale' : 'purchase_invoice',
        id: documentId.value,
        amount: amount.value,
    };
    if (await save.run(() => api('POST', `/payments/${using.value!.id}/allocations`, body, key))) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Payments" description="Money in and out of this branch. Online payments are a sandbox: no provider is connected yet." />
    <ListState :items :busy :error :next empty="No payments yet." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Time</TableHead>
                    <TableHead>Who</TableHead>
                    <TableHead>Paid by</TableHead>
                    <TableHead>State</TableHead>
                    <TableHead class="text-right">In</TableHead>
                    <TableHead class="text-right">Out</TableHead>
                    <TableHead class="text-right">Advance</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="payment in items" :key="payment.id">
                    <TableCell>{{ formatTime(payment.created_at, session.context!.tenant.timezone) }}</TableCell>
                    <TableCell class="font-medium">{{ payment.party ?? 'Walk-in' }}</TableCell>
                    <TableCell>
                        {{ modes[payment.mode] }}
                        <span v-if="payment.reference" class="block text-xs text-muted-foreground">{{ payment.reference }}</span>
                    </TableCell>
                    <TableCell>
                        {{ words(payment.status) }}
                        <strong v-if="payment.mismatch" class="block text-xs font-medium text-destructive">The provider reported another amount</strong>
                    </TableCell>
                    <TableCell class="text-right tabular-nums">{{ payment.direction === 'in' ? money(payment.amount) : '' }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ payment.direction === 'out' ? money(payment.amount) : '' }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ left(payment) ? money(rupeesOf(left(payment))) : '' }}</TableCell>
                    <TableCell class="text-right">
                        <Button v-if="left(payment)" size="sm" variant="outline" :aria-label="`Use the advance of ${payment.party}`" @click="start(payment)">
                            Use
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="`Use the advance of ${using?.party}`"
        :description="using ? `${money(rupeesOf(left(using)))} of it is left.` : ''"
        :error="save.error.value"
        :busy="save.busy.value"
        submit-label="Settle"
        @submit="submit"
    >
        <SelectField
            v-model="documentId"
            label="Unpaid invoice"
            :options="[{ value: 0, label: 'Choose…' }, ...documents.map((item) => ({ value: item.id, label: `${item.number}, ${money(item.open)} unpaid` }))]"
            @change="propose"
        />
        <FormField v-model="amount" label="Amount" inputmode="decimal" required />
    </ModalForm>
</template>

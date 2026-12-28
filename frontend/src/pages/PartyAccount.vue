<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import TenderFields from '@/components/TenderFields.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { formatDate, money, settle, tenderOf } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { OpenDocument, TenderForm } from '@/lib/types';
import { useSession } from '@/stores/session';

/** The account of a customer or a supplier: what is open, what happened, and paying it. */
const props = defineProps<{ party: 'customer' | 'supplier'; id: string }>();

interface Line {
    id: number;
    entry_date: string;
    branch: string;
    narration: string;
    debit: string;
    credit: string;
}

interface Ledger {
    data: Line[];
    name: string;
    balance: string;
    next_before: number | null;
}

const session = useSession();
const isCustomer = props.party === 'customer';
const { busy, error, run } = useRequest();
const ledger = ref<Ledger>();
const documents = ref<OpenDocument[]>([]);
const path = `/${props.party}s/${props.id}/ledger`;

const load = () =>
    run(async () => {
        const [lines, open] = await Promise.all([
            api<Ledger>('GET', path),
            api<{ data: OpenDocument[] }>('GET', `/open-documents?${props.party}_id=${props.id}`),
        ]);
        ledger.value = lines;
        documents.value = open.data;
    });
const more = () =>
    run(async () => {
        const page = await api<Ledger>('GET', `${path}?before=${ledger.value!.next_before}`);
        ledger.value = { ...page, data: [...ledger.value!.data, ...page.data] };
    });
onMounted(load);

/** What is owed, in the direction this kind of account usually has. Below zero, it is an advance. */
const owed = computed(() => Number(ledger.value?.balance ?? 0) * (isCustomer ? 1 : -1));

const open = ref(false);
const pay = useRequest();
const direction = ref<'in' | 'out'>('in');
const tender = ref<TenderForm>({ mode: 'cash', amount: '', reference: '' });
const usual = isCustomer ? 'in' : 'out';
const settles = computed(() => (direction.value === usual ? settle(tender.value.amount, documents.value) : []));
let key = '';

function start(way: 'in' | 'out') {
    key = newKey();
    pay.error.value = '';
    direction.value = way;
    const amount = way === usual ? owed.value : -owed.value;
    tender.value = { mode: isCustomer ? 'cash' : 'bank_transfer', amount: amount > 0 ? amount.toFixed(2) : '', reference: '' };
    open.value = true;
}

async function submit() {
    const body = {
        direction: direction.value,
        [`${props.party}_id`]: Number(props.id),
        tender: tenderOf(tender.value),
        allocations: settles.value.map((share) => ({ ...share, document: isCustomer ? 'sale' : 'purchase_invoice' })),
    };
    if (await pay.run(() => api('POST', '/payments', body, key))) {
        open.value = false;
        await load();
    }
}

const actions = computed(() =>
    isCustomer
        ? [
              { way: 'in' as const, label: 'Receive money', show: session.here('payments.collect') },
              { way: 'out' as const, label: 'Give advance back', show: session.here('payments.refund') && owed.value < 0 },
          ]
        : [
              { way: 'out' as const, label: 'Pay supplier', show: session.here('payments.approve') },
              { way: 'in' as const, label: 'Receive refund', show: session.here('payments.approve') },
          ],
);
const title = computed(() => actions.value.find((action) => action.way === direction.value)!.label);
</script>

<template>
    <PageHeader
        :title="ledger?.name ?? 'Account'"
        :description="ledger && `${owed < 0 ? 'Advance' : isCustomer ? 'Owes us' : 'We owe'} ${money(Math.abs(owed).toFixed(2))} over all branches.`"
    >
        <div v-if="ledger" class="flex gap-2">
            <template v-for="action in actions" :key="action.way">
                <Button v-if="action.show" :variant="action.way === usual ? 'default' : 'outline'" @click="start(action.way)">{{ action.label }}</Button>
            </template>
        </div>
    </PageHeader>
    <ErrorNote :message="error" class="mb-4" />
    <template v-if="ledger">
        <h2 class="mb-3 text-lg font-semibold">Unpaid in this branch</h2>
        <ListState :items="documents" :busy error="" :next="undefined" empty="Nothing is unpaid.">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Invoice</TableHead>
                        <TableHead>{{ isCustomer ? 'Date' : 'Due' }}</TableHead>
                        <TableHead class="text-right">Total</TableHead>
                        <TableHead class="text-right">Unpaid</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="document in documents" :key="document.id">
                        <TableCell class="font-medium">
                            <RouterLink v-if="isCustomer" :to="`/sales/${document.id}`" class="underline underline-offset-4">{{ document.number }}</RouterLink>
                            <template v-else>{{ document.number }}</template>
                        </TableCell>
                        <TableCell>{{ formatDate(document.dated) }}</TableCell>
                        <TableCell class="text-right tabular-nums">{{ money(document.total) }}</TableCell>
                        <TableCell class="text-right tabular-nums">{{ money(document.open) }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </ListState>
        <h2 class="mb-3 mt-8 text-lg font-semibold">History</h2>
        <ListState :items="ledger.data" :busy error="" :next="ledger.next_before ? 'more' : undefined" empty="Nothing yet." @more="more">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Date</TableHead>
                        <TableHead>Branch</TableHead>
                        <TableHead>What</TableHead>
                        <TableHead class="text-right">Debit</TableHead>
                        <TableHead class="text-right">Credit</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="line in ledger.data" :key="line.id">
                        <TableCell>{{ formatDate(line.entry_date) }}</TableCell>
                        <TableCell>{{ line.branch }}</TableCell>
                        <TableCell class="whitespace-normal">{{ line.narration }}</TableCell>
                        <TableCell class="text-right tabular-nums">{{ Number(line.debit) ? money(line.debit) : '' }}</TableCell>
                        <TableCell class="text-right tabular-nums">{{ Number(line.credit) ? money(line.credit) : '' }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </ListState>
    </template>

    <ModalForm
        v-model:open="open"
        :title="title"
        description="Oldest invoices are settled first. Anything above them is an advance."
        :error="pay.error.value"
        :busy="pay.busy.value"
        submit-label="Record"
        @submit="submit"
    >
        <TenderFields v-model="tender" />
        <ul v-if="settles.length" class="text-sm" aria-label="What this settles">
            <li v-for="share in settles" :key="share.id">
                {{ money(share.amount) }} for {{ documents.find((document) => document.id === share.id)!.number }}
            </li>
        </ul>
    </ModalForm>
</template>

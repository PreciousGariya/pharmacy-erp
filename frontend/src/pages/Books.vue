<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { formatDate, money, optional, paise, rupeesOf, today, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

interface Trial {
    data: { account: string; kind: string; debit: string; credit: string; balance: string }[];
    closed_through: string | null;
    unbalanced: number[];
}

interface Entry {
    id: number;
    entry_date: string;
    reference_type: string;
    narration: string;
    posted_by: string | null;
    reversed: boolean;
    lines: { account: string; party: string | null; debit: string; credit: string }[];
}

/** What may be posted by hand. The other accounts change only through their documents. */
const manual = [
    'bank',
    'gst_input',
    'gst_output',
    'opening_balance',
    'sales',
    'other_income',
    'cost_of_goods',
    'stock_differences',
    'purchase_differences',
    'cash_differences',
    'expenses',
];

const session = useSession();
const now = today(session.context!.tenant.timezone);
const period = reactive({ from: `${now.slice(0, 8)}01`, to: now });
const trial = ref<Trial>();
const report = useRequest();
const loadTrial = () =>
    report.run(async () => {
        trial.value = await api<Trial>('GET', `/accounting/trial-balance?from=${period.from}&to=${period.to}`);
    });
const entries = useList<Entry>(() => '/journal-entries');
const load = () => Promise.all([loadTrial(), entries.load()]);
onMounted(load);

const save = useRequest();
const writing = ref(false);
const blank = () => ({ account: 'expenses', side: 'debit' as 'debit' | 'credit', amount: '' });
const form = reactive({ date: '', narration: '', lines: [blank()] });
const off = computed(() =>
    form.lines.reduce((sum, line) => sum + (line.side === 'debit' ? 1 : -1) * paise(line.amount), 0),
);
let key = '';

function startEntry() {
    key = newKey();
    save.error.value = '';
    Object.assign(form, { date: now, narration: '', lines: [blank(), { ...blank(), account: 'bank', side: 'credit' }] });
    writing.value = true;
}

async function submitEntry() {
    const body = {
        date: form.date,
        narration: form.narration,
        lines: form.lines.map((line) => ({
            account: line.account,
            debit: `${line.side === 'credit' ? '-' : ''}${line.amount.trim()}`,
        })),
    };
    if (await save.run(() => api('POST', '/journal-entries', body, key))) {
        writing.value = false;
        await load();
    }
}

async function reverse(entry: Entry) {
    if (await entries.run(() => api('POST', `/journal-entries/${entry.id}/reversal`))) {
        await load();
    }
}

const closing = ref(false);
const close = reactive({ through: '', reason: '' });

function startClose() {
    save.error.value = '';
    Object.assign(close, { through: trial.value?.closed_through ?? '', reason: '' });
    closing.value = true;
}

async function submitClose() {
    const body = { through: optional(close.through), reason: close.reason };
    if (await save.run(() => api('PUT', '/accounting/closed-through', body))) {
        closing.value = false;
        await loadTrial();
    }
}

const amount = (text: string) => (Number(text) ? money(text) : '');
</script>

<template>
    <PageHeader
        title="Books"
        :description="trial?.closed_through ? `Closed through ${formatDate(trial.closed_through)}.` : 'No day is closed yet.'"
    >
        <div class="flex gap-2">
            <Button v-if="session.can('payments.approve')" variant="outline" @click="startClose">Close days</Button>
            <Button @click="startEntry">Add entry</Button>
        </div>
    </PageHeader>
    <form class="mb-4 flex flex-wrap items-end gap-2" @submit.prevent="loadTrial">
        <FormField v-model="period.from" label="From" type="date" required />
        <FormField v-model="period.to" label="To" type="date" required />
        <Button type="submit" variant="outline" :disabled="report.busy.value">Show</Button>
    </form>
    <ErrorNote
        v-if="trial?.unbalanced.length"
        class="mb-4"
        :message="`Entries ${trial.unbalanced.join(', ')} don’t balance. Report this: the books can’t be trusted.`"
    />
    <h2 class="mb-3 text-lg font-semibold">Trial balance of this branch</h2>
    <ListState :items="trial?.data" :busy="report.busy.value" :error="report.error.value" :next="undefined" empty="Nothing was posted yet.">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Account</TableHead>
                    <TableHead>Kind</TableHead>
                    <TableHead class="text-right">Debits</TableHead>
                    <TableHead class="text-right">Credits</TableHead>
                    <TableHead class="text-right">Balance at the end</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="row in trial?.data" :key="row.account">
                    <TableCell class="font-medium">{{ words(row.account) }}</TableCell>
                    <TableCell>{{ words(row.kind) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ amount(row.debit) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ amount(row.credit) }}</TableCell>
                    <TableCell class="text-right tabular-nums">
                        {{ money(row.balance.replace('-', '')) }} {{ row.balance.startsWith('-') ? 'Cr' : 'Dr' }}
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <h2 class="mb-3 mt-8 text-lg font-semibold">Journal</h2>
    <ListState
        :items="entries.items.value"
        :busy="entries.busy.value"
        :error="entries.error.value"
        :next="entries.next.value"
        empty="Nothing was posted yet."
        @more="entries.more"
    >
        <ul class="divide-y">
            <li v-for="entry in entries.items.value" :key="entry.id" class="p-3 text-sm">
                <div class="flex items-start gap-2">
                    <p class="grow">
                        <strong class="font-medium">{{ entry.narration }}</strong>
                        <span class="block text-muted-foreground">
                            {{ formatDate(entry.entry_date) }}, {{ entry.posted_by ?? 'System' }}{{ entry.reversed ? ', reversed' : '' }}
                        </span>
                    </p>
                    <Button
                        v-if="entry.reference_type === 'manual' && !entry.reversed"
                        size="sm"
                        variant="outline"
                        :aria-label="`Reverse ${entry.narration}`"
                        :disabled="entries.busy.value"
                        @click="reverse(entry)"
                    >
                        Reverse
                    </Button>
                </div>
                <ul class="mt-1 grid max-w-xl gap-0.5">
                    <li v-for="(line, index) in entry.lines" :key="index" class="flex justify-between gap-4 tabular-nums" :class="Number(line.credit) ? 'pl-6' : ''">
                        <span>{{ words(line.account) }}{{ line.party ? `, ${line.party}` : '' }}</span>
                        <span>{{ Number(line.credit) ? `${money(line.credit)} Cr` : `${money(line.debit)} Dr` }}</span>
                    </li>
                </ul>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="writing"
        title="Add entry"
        description="For what no document records, such as rent paid from the bank."
        :error="save.error.value"
        :busy="save.busy.value || off !== 0"
        wide
        @submit="submitEntry"
    >
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.date" label="Date" type="date" :max="now" required />
            <FormField v-model="form.narration" label="What for" maxlength="500" required />
        </div>
        <fieldset v-for="(line, index) in form.lines" :key="index" class="grid gap-3 sm:grid-cols-[1fr_8rem_8rem_auto] sm:items-end">
            <legend class="sr-only">Line {{ index + 1 }}</legend>
            <SelectField v-model="line.account" label="Account" :options="manual.map((value) => ({ value, label: words(value) }))" />
            <SelectField v-model="line.side" label="Side" :options="[{ value: 'debit', label: 'Debit' }, { value: 'credit', label: 'Credit' }]" />
            <FormField v-model="line.amount" label="Amount" inputmode="decimal" required />
            <Button v-if="form.lines.length > 2" type="button" variant="ghost" :aria-label="`Remove line ${index + 1}`" @click="form.lines.splice(index, 1)">Remove</Button>
        </fieldset>
        <div class="flex items-center gap-3 text-sm">
            <Button type="button" variant="outline" size="sm" @click="form.lines.push(blank())">Add line</Button>
            <span aria-live="polite">{{ off ? `${money(rupeesOf(Math.abs(off)))} too much on one side` : '' }}</span>
        </div>
    </ModalForm>

    <ModalForm
        v-model:open="closing"
        title="Close days"
        description="Nothing can be posted on or before this day, in any branch. An earlier day, or none, opens the books again."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submitClose"
    >
        <FormField v-model="close.through" label="Closed through" type="date" :errors="save.fields.value.through" />
        <FormField v-model="close.reason" label="Reason" maxlength="500" required />
    </ModalForm>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { assistantFor } from '@/lib/assistant';
import { formatDate, formatTime, money, today, words } from '@/lib/format';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

interface Report {
    key: string;
    title: string;
    about: string;
    dates: 'period' | 'until' | 'now';
    can_export: boolean;
}

interface Column {
    key: string;
    label: string;
    kind: 'text' | 'words' | 'date' | 'time' | 'percent' | 'number' | 'count' | 'money';
}

type Row = Record<string, string | number | null | undefined>;

interface Result {
    data: Row[];
    columns: Column[];
    totals: (string | null)[];
    count: number;
    branches: number;
}

interface Export {
    id: number;
    title: string;
    format: string;
    status: 'pending' | 'ready' | 'failed' | 'expired';
    date_to: string;
    row_count: number | null;
    problem: string | null;
    created_at: string;
}

const session = useSession();
const route = useRoute();
const router = useRouter();
const zone = session.context!.tenant.timezone;
const now = today(zone);

const reports = ref<Report[]>([]);
const chosen = ref('');
const report = computed(() => reports.value.find(({ key }) => key === chosen.value));
const form = reactive({ from: `${now.slice(0, 8)}01`, to: now, all_branches: false });
const result = ref<Result>();
const reading = useRequest();
const { busy, error } = reading;

// The newest choice wins, whatever order the answers arrive in...
let latest = 0;
async function show() {
    const ticket = ++latest;
    result.value = undefined;
    reading.busy.value = false;
    let answer: Result | undefined;
    await reading.run(async () => {
        const query = new URLSearchParams({ from: form.from, to: form.to, all_branches: String(form.all_branches) });
        answer = await api<Result>('GET', `/reports/${chosen.value}?${query}`);
    });
    if (ticket === latest) {
        result.value = answer;
    }
}

watch(chosen, async (key) => {
    if (key) {
        await router.replace(`/reports/${key}`);
        await show();
    }
});

const right = (column: Column) => ['percent', 'number', 'count', 'money'].includes(column.kind);

function cell(column: Column, value: Row[string]): string {
    if (value === null || value === undefined) {
        return '';
    }
    switch (column.kind) {
        case 'money':
            return money(String(value));
        case 'percent':
            return `${Number(value)}%`;
        case 'date':
            return formatDate(String(value));
        case 'time':
            return formatTime(String(value), zone);
        case 'words':
            return words(String(value));
        case 'number':
        case 'count':
            return Number(value).toLocaleString('en-IN');
        default:
            return String(value);
    }
}

/** The page behind a figure. */
function link(column: Column, row: Row): string | undefined {
    if (['number', 'sale_number'].includes(column.key) && row.sale_id) {
        return `/sales/${row.sale_id}`;
    }
    if (column.key === 'party') {
        return row.customer_id ? `/customers/${row.customer_id}` : `/suppliers/${row.supplier_id}`;
    }
}

const asking = useRequest();
const question = ref('');
/** Who gets the question. */
const provider = ref<string>();

async function ask() {
    await asking.run(async () => {
        const { data } = await api<{ data: { report: string } & typeof form }>('POST', '/assistant/report-questions', { question: question.value });
        Object.assign(form, { from: data.from, to: data.to, all_branches: data.all_branches });
        if (chosen.value === data.report) {
            await show();
        } else {
            chosen.value = data.report;
        }
    });
}

const exports = ref<Export[]>([]);
const exporting = useRequest();
let timer = 0;
let key = newKey();

const loadExports = () =>
    exporting.run(async () => {
        exports.value = (await api<{ data: Export[] }>('GET', '/report-exports')).data;
        clearTimeout(timer);
        if (exports.value.some(({ status }) => status === 'pending')) {
            timer = window.setTimeout(loadExports, 2000);
        }
    });

async function make(format: 'csv' | 'xlsx') {
    if (await exporting.run(() => api('POST', `/reports/${chosen.value}/exports`, { ...form, format }, key))) {
        await loadExports();
    }
    // Another choice is another export. Only a lost answer keeps its key...
    if (exporting.error.value === '') {
        key = newKey();
    }
}
watch([chosen, form], () => (key = newKey()));

const print = () => window.print();

onMounted(async () => {
    await reading.run(async () => {
        reports.value = (await api<{ data: Report[] }>('GET', '/reports')).data;
    });
    chosen.value = reports.value.find(({ key }) => key === route.params.key)?.key ?? reports.value[0]?.key ?? '';
    provider.value = await assistantFor('questions');
    if (reports.value.some((item) => item.can_export)) {
        await loadExports();
    }
});
onBeforeUnmount(() => clearTimeout(timer));
</script>

<template>
    <PageHeader title="Reports" :description="report ? `${report.title}. ${report.about}` : undefined">
        <Button class="print:hidden" variant="outline" :disabled="!result" @click="print">Print or save as PDF</Button>
    </PageHeader>
    <form v-if="provider" class="mb-4 grid max-w-2xl gap-2 print:hidden" @submit.prevent="ask">
        <div class="flex items-start gap-2">
            <FormField
                v-model="question"
                class="grow"
                label="What do you want to know?"
                maxlength="300"
                required
                autocomplete="off"
                placeholder="How much GST did we collect last month?"
                :hint="`Finds the report and its dates. Your words are sent to ${provider}, so leave out patients’ names.`"
            />
            <Button type="submit" variant="outline" class="mt-5" :disabled="asking.busy.value">{{ asking.busy.value ? 'Looking…' : 'Find the report' }}</Button>
        </div>
        <ErrorNote :message="asking.error.value" />
    </form>
    <form class="mb-4 flex flex-wrap items-end gap-3" @submit.prevent="show">
        <SelectField v-model="chosen" label="Report" :options="reports.map((item) => ({ value: item.key, label: item.title }))" />
        <FormField v-if="report?.dates === 'period'" v-model="form.from" label="From" type="date" required />
        <FormField v-if="report && report.dates !== 'now'" v-model="form.to" label="To" type="date" required />
        <label v-if="(session.context?.branches.length ?? 0) > 1" class="flex h-9 items-center gap-2 text-sm">
            <input v-model="form.all_branches" type="checkbox" class="size-4 accent-primary" />
            All my branches
        </label>
        <Button type="submit" class="print:hidden" variant="outline" :disabled="busy || !report">Show</Button>
        <template v-if="report?.can_export">
            <Button type="button" class="print:hidden" variant="outline" :disabled="exporting.busy.value" @click="make('xlsx')">Export to Excel</Button>
            <Button type="button" class="print:hidden" variant="outline" :disabled="exporting.busy.value" @click="make('csv')">Export to CSV</Button>
        </template>
    </form>
    <ErrorNote :message="error || exporting.error.value" />

    <section v-if="exports.length" aria-labelledby="exports-title" class="mb-6 print:hidden">
        <h2 id="exports-title" class="mb-2 font-medium">My exports</h2>
        <ul class="divide-y rounded-lg border bg-card text-sm">
            <li v-for="item in exports.slice(0, 5)" :key="item.id" class="flex flex-wrap items-center gap-2 p-3">
                <span class="grow">
                    {{ item.title }}, {{ item.format.toUpperCase() }}, asked {{ formatTime(item.created_at, zone) }}
                </span>
                <a
                    v-if="item.status === 'ready'"
                    :href="`/api/v1/report-exports/${item.id}`"
                    :aria-label="`Download ${item.title}, ${item.format.toUpperCase()}`"
                    class="underline underline-offset-4"
                    download
                >Download</a>
                <span v-else-if="item.status === 'pending'" role="status">Being made…</span>
                <span v-else>{{ item.problem ?? 'Its week is over' }}</span>
            </li>
        </ul>
    </section>

    <p v-if="busy" role="status" class="text-sm text-muted-foreground">Loading…</p>
    <template v-if="result && report">
        <p class="mb-2 text-sm text-muted-foreground">
            {{ result.branches > 1 ? `${result.branches} branches` : session.branch?.name }}.
            {{ result.count > result.data.length ? `The first ${result.data.length} of ${result.count} rows. The totals and exports cover all.` : `${result.count} rows.` }}
        </p>
        <p v-if="!result.count" class="rounded-lg border bg-card p-6 text-center text-muted-foreground">Nothing in this time.</p>
        <div v-else class="rounded-lg border bg-card">
            <Table :aria-label="report.title">
                <TableHeader>
                    <TableRow>
                        <TableHead v-for="column in result.columns" :key="column.key" :class="right(column) && 'text-right'">{{ column.label }}</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(row, index) in result.data" :key="index">
                        <TableCell v-for="column in result.columns" :key="column.key" :class="right(column) ? 'text-right tabular-nums' : 'whitespace-normal'">
                            <RouterLink v-if="link(column, row)" :to="link(column, row)!" class="underline underline-offset-4">{{ cell(column, row[column.key]) }}</RouterLink>
                            <template v-else>{{ cell(column, row[column.key]) }}</template>
                        </TableCell>
                    </TableRow>
                </TableBody>
                <TableFooter v-if="result.totals.some((total) => total !== null)">
                    <TableRow>
                        <TableCell v-for="(column, index) in result.columns" :key="column.key" :class="right(column) && 'text-right tabular-nums'">
                            {{ result.totals[index] !== null ? cell(column, result.totals[index]) : index === 0 ? 'Total' : '' }}
                        </TableCell>
                    </TableRow>
                </TableFooter>
            </Table>
        </div>
    </template>
</template>

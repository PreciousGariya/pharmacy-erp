<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import { useRoute } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { formatDate, formatTime, words } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Bucket, RecallSummary } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Recall extends RecallSummary {
    in_transit: number;
    stock: { branch: string; location: string; bucket: Bucket; quantity: number }[];
    receipts: { branch: string; number: string; supplier: string; received_on: string; quantity: number; returned: number }[];
    sales: {
        branch: string;
        sale_id: number;
        number: string;
        sold_on: string;
        quantity: number;
        returned: number;
        customer_name: string | null;
        customer_phone: string | null;
    }[];
    sales_truncated: boolean;
    actions: { branch: string; note: string; created_by: string; created_at: string }[];
}

const route = useRoute();
const session = useSession();
const zone = session.context!.tenant.timezone;
const { error, run } = useRequest();
const recall = ref<Recall>();
const load = () =>
    run(async () => {
        recall.value = (await api<{ data: Recall }>('GET', `/recalls/${route.params.id}`)).data;
    });
onMounted(load);
const held = computed(() => recall.value?.stock.reduce((sum, row) => sum + row.quantity, 0) ?? 0);

const save = useRequest();
const step = ref<'note' | 'close'>('note');
const open = ref(false);
const form = reactive({ text: '', withdraw: false });

function start(next: 'note' | 'close') {
    step.value = next;
    save.error.value = '';
    Object.assign(form, { text: '', withdraw: false });
    open.value = true;
}

async function submit() {
    const path = `/recalls/${route.params.id}`;
    const sent = await save.run(() =>
        step.value === 'note'
            ? api('POST', `${path}/actions`, { note: form.text })
            : api('POST', `${path}/close`, { withdraw: form.withdraw, outcome: form.text }),
    );
    if (sent) {
        open.value = false;
        await load();
    }
}
</script>

<template>
    <PageHeader
        :title="recall ? `Recall of ${recall.medicine} ${recall.batch_no}` : 'Recall'"
        :description="recall && `${words(recall.status)}. ${recall.reason}${recall.notice ? `, notice ${recall.notice}` : ''}. Opened by ${recall.opened_by}.`"
    >
        <div v-if="recall?.status === 'open'" class="flex gap-2">
            <Button
                v-if="['inventory.adjust', 'inventory.approve', 'prescriptions.verify'].some(session.here)"
                variant="outline"
                @click="start('note')"
            >
                Add note
            </Button>
            <Button v-if="session.here('inventory.approve')" @click="start('close')">End recall</Button>
        </div>
    </PageHeader>
    <ErrorNote :message="error" class="mb-4" />
    <div v-if="recall" class="grid gap-8">
        <p v-if="recall.outcome" class="rounded-md border bg-card p-3 text-sm">{{ recall.outcome }} ({{ recall.closed_by }})</p>
        <section aria-labelledby="stock-title">
            <h2 id="stock-title" class="mb-1 text-lg font-semibold">Still here: {{ held }} {{ recall.base_unit }}</h2>
            <p class="mb-3 text-sm text-muted-foreground">
                In the branches you can see.<template v-if="recall.in_transit"> Another {{ recall.in_transit }} are on the way between branches.</template>
            </p>
            <ListState :items="recall.stock" :busy="false" error="" :next="undefined" empty="No pack is left.">
                <ul class="divide-y text-sm">
                    <li v-for="(row, index) in recall.stock" :key="index" class="p-3">
                        {{ row.branch }}, {{ row.location }}, {{ row.bucket }}: <strong>{{ row.quantity }}</strong>
                    </li>
                </ul>
            </ListState>
        </section>
        <section aria-labelledby="sales-title">
            <h2 id="sales-title" class="mb-3 text-lg font-semibold">Sold to</h2>
            <ListState :items="recall.sales" :busy="false" error="" :next="undefined" empty="None was sold.">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Sale</TableHead>
                            <TableHead>Date</TableHead>
                            <TableHead>Buyer</TableHead>
                            <TableHead class="text-right">Quantity</TableHead>
                            <TableHead class="text-right">Returned</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="(sale, index) in recall.sales" :key="index">
                            <TableCell class="font-medium">{{ sale.number }}<span class="block text-xs font-normal text-muted-foreground">{{ sale.branch }}</span></TableCell>
                            <TableCell>{{ formatDate(sale.sold_on) }}</TableCell>
                            <TableCell>{{ [sale.customer_name, sale.customer_phone].filter(Boolean).join(', ') || 'Not known' }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ sale.quantity }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ sale.returned || '—' }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </ListState>
            <p v-if="recall.sales_truncated" class="mt-2 text-sm font-medium">There are more sales than these 500.</p>
        </section>
        <section aria-labelledby="receipts-title">
            <h2 id="receipts-title" class="mb-3 text-lg font-semibold">Came from</h2>
            <ListState :items="recall.receipts" :busy="false" error="" :next="undefined" empty="No receipt has this batch.">
                <ul class="divide-y text-sm">
                    <li v-for="(row, index) in recall.receipts" :key="index" class="p-3">
                        <strong class="font-medium">{{ row.supplier }}</strong>, {{ row.number }} at {{ row.branch }} on {{ formatTime(row.received_on, zone) }}:
                        {{ row.quantity }} received, {{ row.returned }} sent back
                    </li>
                </ul>
            </ListState>
        </section>
        <section aria-labelledby="actions-title">
            <h2 id="actions-title" class="mb-3 text-lg font-semibold">What was done</h2>
            <ListState :items="recall.actions" :busy="false" error="" :next="undefined" empty="Nothing was noted yet.">
                <ul class="divide-y text-sm">
                    <li v-for="(row, index) in recall.actions" :key="index" class="p-3">
                        {{ row.note }}
                        <span class="block text-muted-foreground">{{ row.created_by }}, {{ row.branch }}, {{ formatTime(row.created_at, zone) }}</span>
                    </li>
                </ul>
            </ListState>
        </section>
    </div>

    <ModalForm
        v-model:open="open"
        :title="step === 'note' ? 'Add note' : 'End recall'"
        :description="step === 'note' ? 'Say what the branch did. Leave out names and health details.' : 'The batch can’t be sold again after a completed recall.'"
        :error="save.error.value"
        :busy="save.busy.value"
        :submit-label="step === 'note' ? 'Save' : 'End recall'"
        @submit="submit"
    >
        <SelectField
            v-if="step === 'close'"
            v-model="form.withdraw"
            label="Why it ends"
            :options="[
                { value: false, label: 'No pack is left' },
                { value: true, label: 'It was a mistake: keep the batch blocked' },
            ]"
        />
        <FormField v-model="form.text" :label="step === 'note' ? 'Note' : 'Outcome'" maxlength="500" required />
    </ModalForm>
</template>

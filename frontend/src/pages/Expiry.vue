<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { formatDate, money, optional, today, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Batch, Bucket } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Row {
    batch_id: number;
    medicine: string;
    base_unit: string;
    batch_no: string;
    expires_on: string;
    batch_status: Batch['status'];
    location_id: number;
    location: string;
    bucket: Bucket;
    quantity: number;
    supplier: string | null;
    receipt_number: string | null;
    value?: string;
}

interface Low {
    medicine_id: number;
    medicine: string;
    base_unit: string;
    reorder_level: number;
    saleable: number;
    on_order: number;
}

const session = useSession();
const now = today(session.context!.tenant.timezone);
const within = ref(90);
const list = useList<Row>(() => `/expiry?within=${within.value}`);
const { items, next, busy, error } = list;
const low = useList<Low>(() => '/low-stock');
onMounted(() => Promise.all([list.load(), low.load()]));

/** Only stock nobody may sell can be destroyed. The server checks it again. */
const useless = (row: Row) => row.expires_on < now || row.batch_status === 'recalled' || row.bucket !== 'saleable';

const open = ref(false);
const save = useRequest();
const done = ref('');
const chosen = ref<Row>();
const form = reactive({ quantity: '' as string | number, reason: '', method: '', witness: '', certificate: '' });

function start(row: Row) {
    chosen.value = row;
    save.error.value = '';
    done.value = '';
    const reason = row.batch_status === 'recalled' ? 'Recalled' : row.expires_on < now ? 'Expired' : '';
    Object.assign(form, { quantity: row.quantity, reason, method: '', witness: '', certificate: '' });
    open.value = true;
}

async function submit() {
    const row = chosen.value!;
    const body = {
        kind: 'disposal',
        location_id: row.location_id,
        reason: form.reason,
        method: form.method,
        witness: optional(form.witness),
        certificate: optional(form.certificate),
        lines: [{ batch_id: row.batch_id, bucket: row.bucket, quantity: -Number(form.quantity) }],
    };
    if (await save.run(() => api('POST', '/inventory/adjustments', body))) {
        open.value = false;
        done.value = `The disposal of ${row.medicine} ${row.batch_no} waits for approval under Counts and corrections.`;
    }
}
</script>

<template>
    <PageHeader title="Expiry and low stock" description="Expired, recalled and damaged stock can’t be sold. Return it to its supplier or destroy it." />
    <p v-if="done" role="status" class="mb-4 rounded-md border border-primary bg-card p-3 text-sm">{{ done }}</p>
    <form class="mb-4 flex items-end gap-2" @submit.prevent="list.load">
        <SelectField
            v-model="within"
            label="Expires within"
            :options="[
                { value: 0, label: 'Already or today' },
                { value: 30, label: '30 days' },
                { value: 90, label: '90 days' },
                { value: 180, label: '180 days' },
            ]"
        />
        <Button type="submit" variant="outline">Show</Button>
    </form>
    <ListState :items :busy :error :next empty="Nothing expires in this time, and nothing is recalled or damaged." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Medicine</TableHead>
                    <TableHead>Expires</TableHead>
                    <TableHead>Place</TableHead>
                    <TableHead class="text-right">Quantity</TableHead>
                    <TableHead v-if="session.here('finance.cost.view')" class="text-right">Cost</TableHead>
                    <TableHead>From</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="row in items" :key="`${row.batch_id}-${row.location_id}-${row.bucket}`">
                    <TableCell>
                        <span class="font-medium">{{ row.medicine }}</span>
                        <span class="block text-xs text-muted-foreground">Batch {{ row.batch_no }}</span>
                    </TableCell>
                    <TableCell>
                        {{ formatDate(row.expires_on) }}
                        <Badge v-if="row.expires_on < now" variant="destructive">Expired</Badge>
                        <Badge v-if="row.batch_status !== 'active'" variant="secondary">{{ words(row.batch_status) }}</Badge>
                    </TableCell>
                    <TableCell>{{ row.location }}, {{ row.bucket }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ row.quantity }} {{ row.base_unit }}</TableCell>
                    <TableCell v-if="session.here('finance.cost.view')" class="text-right tabular-nums">{{ money(row.value) }}</TableCell>
                    <TableCell>{{ row.supplier ? `${row.supplier}, ${row.receipt_number}` : '—' }}</TableCell>
                    <TableCell class="text-right">
                        <Button
                            v-if="useless(row) && session.here('inventory.adjust')"
                            size="sm"
                            variant="outline"
                            :aria-label="`Destroy ${row.medicine} ${row.batch_no}, ${row.bucket}`"
                            @click="start(row)"
                        >
                            Destroy
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <h2 class="mb-3 mt-8 text-lg font-semibold">Below the reorder level</h2>
    <ListState :items="low.items.value" :busy="low.busy.value" :error="low.error.value" :next="undefined" empty="Every medicine is above its level.">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Medicine</TableHead>
                    <TableHead class="text-right">Can be sold</TableHead>
                    <TableHead class="text-right">Reorder level</TableHead>
                    <TableHead class="text-right">On order</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="row in low.items.value" :key="row.medicine_id">
                    <TableCell class="font-medium">{{ row.medicine }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ row.saleable }} {{ row.base_unit }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ row.reorder_level }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ row.on_order || '—' }}</TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="`Destroy ${chosen?.medicine} ${chosen?.batch_no}`"
        description="Someone else must approve before the stock goes. Follow the rules for this kind of waste."
        :error="save.error.value"
        :busy="save.busy.value"
        submit-label="Submit for approval"
        @submit="submit"
    >
        <FormField v-model="form.quantity" :label="`Quantity (${chosen?.base_unit})`" type="number" min="1" :max="chosen?.quantity" required />
        <FormField v-model="form.reason" label="Reason" maxlength="500" required />
        <FormField v-model="form.method" label="How and by whom" maxlength="255" required />
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.witness" label="Witness" maxlength="255" />
            <FormField v-model="form.certificate" label="Certificate number" maxlength="100" />
        </div>
    </ModalForm>
</template>

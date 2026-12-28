<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { formatDate, formatTime, optional, today, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Balance, Batch, Bucket, Location } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Movement {
    id: number;
    location: string;
    bucket: Bucket;
    quantity: number;
    kind: string;
    reference_type: string;
    reference_id: number | null;
    reason: string | null;
    created_at: string;
    unit_cost?: string;
}

const session = useSession();
const filter = reactive({ search: '', bucket: '' as Bucket | '', expiring: '' });
const list = useList<Balance>(() => {
    const query = new URLSearchParams({ search: filter.search });
    if (filter.bucket) query.set('bucket', filter.bucket);
    if (filter.expiring) query.set('expiring_in', filter.expiring);

    return `/inventory/balances?${query}`;
});
const { items, next, busy, error } = list;
const locations = ref<Location[]>([]);
const setup = useRequest();
const now = today(session.context!.tenant.timezone);
const buckets = (['saleable', 'quarantine', 'damaged'] as const).map((value) => ({ value, label: words(value) }));

onMounted(async () => {
    await list.load();
    await setup.run(async () => {
        locations.value = (await api<{ data: Location[] }>('GET', '/locations')).data;
    });
});

const selected = ref<Balance>();
const moving = ref(false);
const move = useRequest();
const moveForm = reactive({ to_location_id: 0, to_bucket: 'quarantine' as Bucket, quantity: '', reason: '' });

function openMove(balance: Balance) {
    selected.value = balance;
    move.error.value = '';
    Object.assign(moveForm, {
        to_location_id: balance.location_id,
        to_bucket: balance.bucket === 'saleable' ? 'quarantine' : 'saleable',
        quantity: String(balance.quantity),
        reason: '',
    });
    moving.value = true;
}

async function submitMove() {
    const from = selected.value!;
    const moved = await move.run(() =>
        api('POST', '/inventory/moves', {
            ...moveForm,
            quantity: Number(moveForm.quantity),
            batch_id: from.batch_id,
            from_location_id: from.location_id,
            from_bucket: from.bucket,
        }),
    );
    if (moved) {
        moving.value = false;
        await list.load();
    }
}

const changing = ref(false);
const change = useRequest();
const batchForm = reactive({ status: 'active' as Batch['status'], reason: '', notice: '' });

function openBatch(balance: Balance) {
    selected.value = balance;
    change.error.value = '';
    Object.assign(batchForm, { status: balance.batch_status, reason: '', notice: '' });
    changing.value = true;
}

async function submitBatch() {
    if (await change.run(() => api('PATCH', `/batches/${selected.value!.batch_id}`, { ...batchForm, notice: optional(batchForm.notice) }))) {
        changing.value = false;
        await list.load();
    }
}

const showHistory = ref(false);
const history = useList<Movement>(() => `/inventory/movements?batch_id=${selected.value!.batch_id}`);

async function openHistory(balance: Balance) {
    selected.value = balance;
    history.items.value = undefined;
    showHistory.value = true;
    await history.load();
}
</script>

<template>
    <PageHeader title="Stock" :description="`What ${session.branch?.name} holds, by batch and location.`" />
    <form class="mb-4 flex flex-wrap items-end gap-3" role="search" @submit.prevent="list.load">
        <FormField v-model="filter.search" class="w-64" label="Search" type="search" placeholder="Medicine, SKU or batch" />
        <SelectField v-model="filter.bucket" label="State" :options="[{ value: '', label: 'Any' }, ...buckets]" />
        <SelectField
            v-model="filter.expiring"
            label="Expires"
            :options="[
                { value: '', label: 'Any time' },
                { value: '0', label: 'Already or today' },
                { value: '30', label: 'Within 30 days' },
                { value: '90', label: 'Within 90 days' },
            ]"
        />
        <Button type="submit" variant="outline">Show</Button>
    </form>
    <ListState :items :busy :error="error || setup.error.value" :next empty="No stock found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Medicine</TableHead>
                    <TableHead>Batch</TableHead>
                    <TableHead>Expires</TableHead>
                    <TableHead>Location</TableHead>
                    <TableHead>State</TableHead>
                    <TableHead class="text-right">Quantity</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="row in items" :key="`${row.location_id}:${row.batch_id}:${row.bucket}`">
                    <TableCell class="font-medium">{{ row.medicine }}</TableCell>
                    <TableCell>
                        {{ row.batch_no }}
                        <Badge v-if="row.batch_status !== 'active'" variant="destructive">{{ words(row.batch_status) }}</Badge>
                    </TableCell>
                    <TableCell>
                        {{ formatDate(row.expires_on) }}
                        <Badge v-if="row.expires_on < now" variant="destructive">Expired</Badge>
                    </TableCell>
                    <TableCell>{{ row.location }}</TableCell>
                    <TableCell>{{ words(row.bucket) }}</TableCell>
                    <TableCell class="text-right tabular-nums">
                        {{ row.quantity }} {{ row.base_unit }}
                        <div v-if="row.reserved" class="text-xs text-muted-foreground">{{ row.reserved }} reserved</div>
                    </TableCell>
                    <TableCell class="space-x-2 text-right">
                        <Button variant="ghost" size="sm" :aria-label="`History of ${row.medicine} ${row.batch_no}`" @click="openHistory(row)">
                            History
                        </Button>
                        <Button
                            v-if="session.here('inventory.adjust') || session.here('inventory.approve')"
                            variant="outline"
                            size="sm"
                            :aria-label="`Move ${row.medicine} ${row.batch_no}`"
                            @click="openMove(row)"
                        >
                            Move
                        </Button>
                        <Button
                            v-if="session.here('inventory.approve')"
                            variant="outline"
                            size="sm"
                            :aria-label="`Block or recall ${row.medicine} ${row.batch_no}`"
                            @click="openBatch(row)"
                        >
                            Block
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="moving"
        title="Move stock"
        :description="`${selected?.medicine} ${selected?.batch_no}: ${selected?.quantity} ${selected?.base_unit} in ${selected?.location}, ${selected?.bucket}.`"
        :error="move.error.value"
        :busy="move.busy.value"
        submit-label="Move"
        @submit="submitMove"
    >
        <SelectField
            v-model="moveForm.to_location_id"
            label="To location"
            :options="locations.filter((item) => item.status === 'active').map((item) => ({ value: item.id, label: `${item.code}: ${item.name}` }))"
        />
        <SelectField v-model="moveForm.to_bucket" label="As" :options="buckets" />
        <FormField v-model="moveForm.quantity" label="Quantity (base units)" type="number" min="1" :max="selected?.quantity" required />
        <FormField v-model="moveForm.reason" label="Reason" maxlength="500" required />
    </ModalForm>

    <ModalForm
        v-model:open="changing"
        title="Block or recall batch"
        :description="`${selected?.medicine} ${selected?.batch_no}. A blocked or recalled batch can’t be sold in any branch.`"
        :error="change.error.value"
        :busy="change.busy.value"
        @submit="submitBatch"
    >
        <SelectField
            v-model="batchForm.status"
            label="Status"
            :options="[
                { value: 'active', label: 'Active' },
                { value: 'blocked', label: 'Blocked' },
                { value: 'recalled', label: 'Recalled' },
            ]"
        />
        <FormField v-model="batchForm.reason" label="Reason" maxlength="500" required />
        <FormField v-if="batchForm.status === 'recalled'" v-model="batchForm.notice" label="Notice number" maxlength="255" hint="Of the maker or the authority." />
    </ModalForm>

    <Dialog v-model:open="showHistory">
        <DialogContent class="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
            <DialogHeader>
                <DialogTitle>History of {{ selected?.medicine }} {{ selected?.batch_no }}</DialogTitle>
                <DialogDescription>In this branch, newest first. Entries can’t be changed.</DialogDescription>
            </DialogHeader>
            <div class="min-w-0">
                <ListState
                    :items="history.items.value"
                    :busy="history.busy.value"
                    :error="history.error.value"
                    :next="history.next.value"
                    empty="No movements."
                    @more="history.more"
                >
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Time</TableHead>
                                <TableHead>What</TableHead>
                                <TableHead>Place</TableHead>
                                <TableHead class="text-right">Change</TableHead>
                                <TableHead v-if="session.here('finance.cost.view')" class="text-right">Unit cost</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="row in history.items.value" :key="row.id">
                                <TableCell>{{ formatTime(row.created_at, session.context!.tenant.timezone) }}</TableCell>
                                <TableCell class="whitespace-normal">
                                    {{ words(row.kind) }}
                                    <span v-if="row.reference_id" class="text-muted-foreground">
                                        {{ words(row.reference_type) }} {{ row.reference_id }}
                                    </span>
                                    <div v-if="row.reason" class="text-xs text-muted-foreground">{{ row.reason }}</div>
                                </TableCell>
                                <TableCell>{{ row.location }}, {{ row.bucket }}</TableCell>
                                <TableCell class="text-right tabular-nums">
                                    {{ row.quantity > 0 ? '+' : '' }}{{ row.quantity }}
                                </TableCell>
                                <TableCell v-if="session.here('finance.cost.view')" class="text-right tabular-nums">
                                    {{ row.unit_cost ?? '—' }}
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </ListState>
            </div>
        </DialogContent>
    </Dialog>
</template>

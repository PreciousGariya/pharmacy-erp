<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { formatTime, money, optional } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { CashShift } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const zone = session.context!.tenant.timezone;
const me = session.me!.user.id;
const list = useList<CashShift>(() => '/cash-shifts');
const { items, next, busy, error } = list;
onMounted(list.load);
const mine = computed(() => items.value?.find((shift) => shift.status === 'open' && shift.user_id === me));

type Step = 'open' | 'move' | 'close';
const steps = {
    open: { title: 'Open cash shift', description: 'Count the cash in the drawer before the first payment.' },
    move: { title: 'Move cash', description: 'For cash that isn’t a customer’s or a supplier’s.' },
    close: { title: 'Close cash shift', description: 'Count the drawer. You’ll see afterwards what it should have held.' },
};
const step = ref<Step>('open');
const open = ref(false);
const save = useRequest();
const form = reactive({ amount: '', notes: '', kind: 'to_bank' as 'to_bank' | 'from_bank' | 'expense' });
let key = '';

function start(next: Step) {
    key = newKey();
    step.value = next;
    save.error.value = '';
    save.fields.value = {};
    Object.assign(form, { amount: '', notes: '', kind: 'to_bank' });
    open.value = true;
}

async function submit() {
    const send = {
        open: () => api('POST', '/cash-shifts', { opening_cash: form.amount }),
        move: () => api('POST', '/cash-shifts/movements', { kind: form.kind, amount: form.amount, reason: form.notes }, key),
        close: () => api('POST', '/cash-shifts/close', { counted_cash: form.amount, notes: optional(form.notes) }),
    }[step.value];
    if (await save.run(send)) {
        open.value = false;
        await list.load();
    }
}

async function approve(shift: CashShift) {
    if (await list.run(() => api('POST', `/cash-shifts/${shift.id}/approval`))) {
        await list.load();
    }
}

const difference = (shift: CashShift) => Number(shift.counted_cash) - Number(shift.expected_cash);
const status = (shift: CashShift) => ({ open: 'Open', closed: 'Waiting for approval', approved: 'Closed' })[shift.status];
</script>

<template>
    <PageHeader title="Cash shifts" description="Each person takes and gives cash from a drawer they counted.">
        <div v-if="items" class="flex gap-2">
            <template v-if="mine">
                <Button variant="outline" @click="start('move')">Move cash</Button>
                <Button @click="start('close')">Close shift</Button>
            </template>
            <Button v-else @click="start('open')">Open shift</Button>
        </div>
    </PageHeader>
    <ListState :items :busy :error :next empty="No shifts yet." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Person</TableHead>
                    <TableHead>Opened</TableHead>
                    <TableHead>Closed</TableHead>
                    <TableHead class="text-right">Started with</TableHead>
                    <TableHead class="text-right">Counted</TableHead>
                    <TableHead class="text-right">Difference</TableHead>
                    <TableHead>State</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="shift in items" :key="shift.id">
                    <TableCell class="font-medium">{{ shift.user }}</TableCell>
                    <TableCell>{{ formatTime(shift.opened_at, zone) }}</TableCell>
                    <TableCell>{{ shift.closed_at ? formatTime(shift.closed_at, zone) : '—' }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(shift.opening_cash) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(shift.counted_cash ?? undefined) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ shift.counted_cash === null ? '—' : money(difference(shift).toFixed(2)) }}</TableCell>
                    <TableCell class="whitespace-normal">
                        {{ status(shift) }}
                        <span v-if="shift.notes" class="block text-xs text-muted-foreground">{{ shift.notes }}</span>
                    </TableCell>
                    <TableCell class="text-right">
                        <Button
                            v-if="shift.status === 'closed' && shift.user_id !== me && session.here('payments.approve')"
                            size="sm"
                            variant="outline"
                            :aria-label="`Accept the shift of ${shift.user}`"
                            :disabled="busy"
                            @click="approve(shift)"
                        >
                            Accept
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="steps[step].title"
        :description="steps[step].description"
        :error="save.error.value"
        :busy="save.busy.value"
        :submit-label="step === 'close' ? 'Close shift' : step === 'open' ? 'Open' : 'Record'"
        @submit="submit"
    >
        <SelectField
            v-if="step === 'move'"
            v-model="form.kind"
            label="What for"
            :options="[
                { value: 'to_bank', label: 'Taken to the bank' },
                { value: 'from_bank', label: 'Brought from the bank' },
                { value: 'expense', label: 'Spent on something small' },
            ]"
        />
        <FormField v-model="form.amount" :label="step === 'move' ? 'Amount' : 'Counted cash'" inputmode="decimal" required autocomplete="off" />
        <FormField
            v-if="step !== 'open'"
            v-model="form.notes"
            :label="step === 'move' ? 'Reason' : 'Notes'"
            maxlength="500"
            :required="step === 'move'"
            :hint="step === 'close' ? 'Needed when the count doesn’t match.' : undefined"
        />
    </ModalForm>
</template>

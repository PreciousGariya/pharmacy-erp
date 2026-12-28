<script setup lang="ts">
import { onMounted, reactive } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { formatDate, today, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useSession } from '@/stores/session';

interface Line {
    id: number;
    sold_on: string;
    sale_number: string;
    classification: string;
    medicine_name: string;
    batch_no: string;
    base_unit: string;
    quantity: number;
    returned: number;
    patient_name: string;
    patient_address: string | null;
    prescriber_name: string;
    prescriber_registration: string | null;
    prescription_number: string;
    prescribed_on: string;
    verified_by: string | null;
    dispensed_by: string;
}

const session = useSession();
const now = today(session.context!.tenant.timezone);
const period = reactive({ from: `${now.slice(0, 8)}01`, to: now });
const list = useList<Line>(() => `/compliance/register?from=${period.from}&to=${period.to}`);
const { items, next, busy, error } = list;
onMounted(list.load);
const print = () => window.print();
</script>

<template>
    <PageHeader
        title="Register of scheduled medicines"
        :description="`${session.branch?.name}. It holds patient data: each viewing is recorded. Your compliance owner must confirm its columns.`"
    >
        <Button class="print:hidden" variant="outline" @click="print">Print</Button>
    </PageHeader>
    <form class="mb-4 flex flex-wrap items-end gap-2" @submit.prevent="list.load">
        <FormField v-model="period.from" label="From" type="date" required />
        <FormField v-model="period.to" label="To" type="date" required />
        <Button type="submit" class="print:hidden" variant="outline" :disabled="busy">Show</Button>
    </form>
    <ListState :items :busy :error :next empty="No scheduled medicine was dispensed in this time." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Date and invoice</TableHead>
                    <TableHead>Medicine</TableHead>
                    <TableHead class="text-right">Quantity</TableHead>
                    <TableHead>Patient</TableHead>
                    <TableHead>Prescriber</TableHead>
                    <TableHead>Pharmacist</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="line in items" :key="line.id" class="align-top">
                    <TableCell>{{ formatDate(line.sold_on) }}<span class="block text-xs">{{ line.sale_number }}</span></TableCell>
                    <TableCell class="whitespace-normal">
                        <span class="font-medium">{{ line.medicine_name }}</span>
                        <span class="block text-xs">{{ words(line.classification) }}, batch {{ line.batch_no }}</span>
                    </TableCell>
                    <TableCell class="text-right tabular-nums">
                        {{ line.quantity }} {{ line.base_unit }}<span v-if="line.returned" class="block text-xs">{{ line.returned }} returned</span>
                    </TableCell>
                    <TableCell class="whitespace-normal">{{ line.patient_name }}<span class="block text-xs">{{ line.patient_address }}</span></TableCell>
                    <TableCell class="whitespace-normal">
                        {{ line.prescriber_name }}<span class="block text-xs">{{ line.prescriber_registration }}</span>
                        <span class="block text-xs">{{ line.prescription_number }} of {{ formatDate(line.prescribed_on) }}</span>
                    </TableCell>
                    <TableCell class="whitespace-normal">
                        {{ line.dispensed_by }}<span v-if="line.verified_by" class="block text-xs">Checked by {{ line.verified_by }}</span>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>
</template>

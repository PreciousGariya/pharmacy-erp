<script setup lang="ts">
import { onMounted, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import StatusBadge from '@/components/StatusBadge.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { formatTime, money, words } from '@/lib/format';
import { useList } from '@/lib/list';
import type { Prescription } from '@/lib/types';
import { allowed, sellers } from '@/router';
import { useSession } from '@/stores/session';

interface Encounter {
    id: number;
    external_id: string;
    kind: 'opd' | 'ipd';
    patient_external_id: string;
    patient_name: string;
    ward: string | null;
    status: 'open' | 'discharged';
    hospital: string;
    opened_at: string;
    discharged_at: string | null;
    orders: { id: number; number: string; status: Prescription['status']; left: number }[];
    sales: { id: number; number: string; total: string }[];
}

const session = useSession();
const zone = session.context!.tenant.timezone;
const search = ref('');
const status = ref<Encounter['status'] | ''>('open');
const list = useList<Encounter>(
    () => `/encounters?search=${encodeURIComponent(search.value)}${status.value && `&status=${status.value}`}`,
);
const { items, next, busy, error } = list;
const maySell = session.here('sales.post') && session.here('prescriptions.dispense');
const maySeeSales = allowed({ here: sellers });
onMounted(list.load);
</script>

<template>
    <PageHeader title="Hospital patients" description="The visits a connected hospital sent, with their orders and charges." />
    <form class="mb-4 flex max-w-2xl flex-wrap items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="grow" label="Search" type="search" placeholder="Patient’s name or visit number" />
        <SelectField
            v-model="status"
            label="Visits"
            :options="[
                { value: 'open', label: 'Open' },
                { value: 'discharged', label: 'Discharged' },
                { value: '', label: 'All' },
            ]"
        />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ListState :items :busy :error :next empty="No visits found." @more="list.more">
        <ul class="divide-y">
            <li v-for="visit in items" :key="visit.id" class="p-4">
                <h2 class="font-medium">
                    {{ visit.patient_name }}
                    <Badge variant="secondary">{{ visit.kind === 'ipd' ? 'Inpatient' : 'Outpatient' }}</Badge>
                    <StatusBadge v-if="visit.status === 'discharged'" class="ml-1" status="discharged" />
                </h2>
                <p class="text-sm text-muted-foreground">
                    {{ visit.hospital }}, patient {{ visit.patient_external_id }}, visit {{ visit.external_id }}<template v-if="visit.ward">, {{ visit.ward }}</template>.
                    Since {{ formatTime(visit.opened_at, zone) }}<template v-if="visit.discharged_at">, until {{ formatTime(visit.discharged_at, zone) }}</template>
                </p>
                <ul class="mt-2 grid gap-1 text-sm">
                    <li v-for="order in visit.orders" :key="order.id">
                        Order {{ order.number }}: {{ order.left ? words(order.status) : 'Dispensed' }}
                        <template v-if="visit.status === 'open' && order.left">
                            <RouterLink v-if="order.status === 'recorded'" :to="{ path: '/prescriptions', query: { search: order.number } }" class="underline underline-offset-4">
                                Check<span class="sr-only"> {{ order.number }}</span>
                            </RouterLink>
                            <RouterLink v-else-if="order.status === 'verified' && maySell" :to="{ path: '/pos', query: { order: order.number } }" class="underline underline-offset-4">
                                Dispense<span class="sr-only"> {{ order.number }}</span>
                            </RouterLink>
                        </template>
                    </li>
                    <li v-for="sale in visit.sales" :key="sale.id">
                        Charge
                        <RouterLink v-if="maySeeSales" :to="`/sales/${sale.id}`" class="underline underline-offset-4">{{ sale.number }}</RouterLink>
                        <template v-else>{{ sale.number }}</template>: {{ money(sale.total) }}
                    </li>
                </ul>
            </li>
        </ul>
    </ListState>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { useRoute } from 'vue-router';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { formatTime, money } from '@/lib/format';
import { useList } from '@/lib/list';
import type { SaleSummary } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const search = ref(String(useRoute().query.search ?? ''));
const list = useList<SaleSummary>(() => `/sales?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
onMounted(list.load);
</script>

<template>
    <PageHeader title="Sales" description="Open a sale for its receipt or to take goods back." />
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Invoice, name or phone" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ListState :items :busy :error :next empty="No sales found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Invoice</TableHead>
                    <TableHead>Time</TableHead>
                    <TableHead>Customer</TableHead>
                    <TableHead>Sold by</TableHead>
                    <TableHead class="text-right">Total</TableHead>
                    <TableHead class="text-right">Returned</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="sale in items" :key="sale.id">
                    <TableCell>
                        <RouterLink :to="`/sales/${sale.id}`" class="font-medium underline underline-offset-4">{{ sale.number }}</RouterLink>
                    </TableCell>
                    <TableCell>{{ formatTime(sale.created_at, session.context!.tenant.timezone) }}</TableCell>
                    <TableCell>{{ sale.customer_name ?? '—' }}</TableCell>
                    <TableCell>{{ sale.sold_by }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(sale.total) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ Number(sale.returned) ? money(sale.returned) : '—' }}</TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>
</template>

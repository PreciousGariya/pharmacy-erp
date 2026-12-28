<script setup lang="ts">
import { onMounted } from 'vue';
import ListState from '@/components/ListState.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Badge } from '@/components/ui/badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { formatTime, words } from '@/lib/format';
import { useList } from '@/lib/list';
import type { RecallSummary } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const list = useList<RecallSummary>(() => '/recalls');
const { items, next, busy, error } = list;
onMounted(list.load);
</script>

<template>
    <PageHeader title="Recalls" description="Recall a batch on the Stock page. It stops selling in every branch at once." />
    <ListState :items :busy :error :next empty="No batch was recalled." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Batch</TableHead>
                    <TableHead>Notice</TableHead>
                    <TableHead>Reason</TableHead>
                    <TableHead>Since</TableHead>
                    <TableHead>State</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="recall in items" :key="recall.id">
                    <TableCell>
                        <RouterLink :to="`/recalls/${recall.id}`" class="font-medium underline underline-offset-4">{{ recall.medicine }} {{ recall.batch_no }}</RouterLink>
                    </TableCell>
                    <TableCell>{{ recall.notice ?? '—' }}</TableCell>
                    <TableCell class="whitespace-normal">{{ recall.reason }}</TableCell>
                    <TableCell>{{ formatTime(recall.created_at, session.context!.tenant.timezone) }}</TableCell>
                    <TableCell><Badge :variant="recall.status === 'open' ? 'default' : 'secondary'">{{ words(recall.status) }}</Badge></TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import type { AuditEvent } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const { busy, error, run } = useRequest();
const events = ref<AuditEvent[]>();
const next = ref<number | null>(null);

const time = new Intl.DateTimeFormat('en-IN', {
    dateStyle: 'medium',
    timeStyle: 'medium',
    timeZone: session.context!.tenant.timezone,
});

const load = () =>
    run(async () => {
        const page = await api<{ data: AuditEvent[]; next_before: number | null }>(
            'GET',
            next.value ? `/audit-events?before=${next.value}` : '/audit-events',
        );
        events.value = [...(events.value ?? []), ...page.data];
        next.value = page.next_before;
    });
onMounted(load);
</script>

<template>
    <PageHeader
        title="Audit trail"
        :description="`Newest first, in ${session.context!.tenant.timezone} time. Events can’t be changed.`"
    />
    <ErrorNote :message="error" />
    <p v-if="!events && busy" role="status">Loading events…</p>
    <div v-if="events" class="rounded-lg border bg-card">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Time</TableHead>
                    <TableHead>Action</TableHead>
                    <TableHead>User</TableHead>
                    <TableHead>Target</TableHead>
                    <TableHead>Details</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="event in events" :key="event.id">
                    <TableCell>{{ time.format(new Date(event.created_at)) }}</TableCell>
                    <TableCell class="font-medium">{{ event.action }}</TableCell>
                    <TableCell>{{ event.actor_user_id ? `User ${event.actor_user_id}` : 'System' }}</TableCell>
                    <TableCell>{{ event.target_type ? `${event.target_type} ${event.target_id}` : '—' }}</TableCell>
                    <TableCell class="whitespace-normal break-all font-mono text-xs">
                        {{ Object.keys(event.details).length ? JSON.stringify(event.details) : '—' }}
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
    <Button v-if="next" variant="outline" class="mt-4" :disabled="busy" @click="load">Show older</Button>
</template>

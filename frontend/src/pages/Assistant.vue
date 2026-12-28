<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { type Job, loadAssistant } from '@/lib/assistant';
import { useRequest } from '@/lib/request';

const jobs: { key: Job; label: string; sends: string }[] = [
    { key: 'invoices', label: 'Read supplier invoices', sends: 'Sends the invoice: your supplier, the goods and what you pay for them.' },
    {
        key: 'prescriptions',
        label: 'Read prescriptions',
        sends: 'Sends patient data: the name, address, prescriber and medicines on the paper. Turn it on only if your organization has decided that this provider may have it.',
    },
    { key: 'questions', label: 'Find a report from a question', sends: 'Sends the question as typed and the names of the person’s reports. Never a figure.' },
];
const { busy, error, run } = useRequest();
const provider = ref<string | null>();
const settings = reactive({ invoices: false, prescriptions: false, questions: false });
const saved = ref(false);

onMounted(() =>
    run(async () => {
        const assistant = await loadAssistant();
        provider.value = assistant.provider;
        Object.assign(settings, assistant.settings);
    }),
);

async function save() {
    saved.value = false;
    saved.value = await run(() => api('PUT', '/assistant', settings));
}
</script>

<template>
    <PageHeader
        title="Assistant"
        description="A language model that fills in forms for people to check. It never saves, orders, dispenses or approves anything."
    />
    <ErrorNote :message="error" class="mb-4" />
    <p v-if="provider === null" class="rounded-lg border bg-card p-6">
        This server has no assistant. Its operator can set one up.
    </p>
    <form v-else-if="provider" class="grid max-w-2xl gap-4" @submit.prevent="save">
        <p>What is sent goes to <strong class="font-medium">{{ provider }}</strong>. The audit trail shows who sent something and when, not what.</p>
        <fieldset class="divide-y rounded-lg border bg-card">
            <legend class="sr-only">What it may do</legend>
            <label v-for="job in jobs" :key="job.key" class="flex gap-3 p-4">
                <input v-model="settings[job.key]" type="checkbox" class="mt-1 size-4 shrink-0 accent-primary" :aria-describedby="`${job.key}-sends`" @change="saved = false" />
                <span>
                    <span class="font-medium">{{ job.label }}</span>
                    <span :id="`${job.key}-sends`" class="block text-sm text-muted-foreground">{{ job.sends }}</span>
                </span>
            </label>
        </fieldset>
        <div class="flex items-center gap-3">
            <Button type="submit" :disabled="busy">Save</Button>
            <p role="status" class="text-sm">{{ saved ? 'Saved.' : '' }}</p>
        </div>
    </form>
</template>

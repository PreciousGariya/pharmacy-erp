<script setup lang="ts">
import { onMounted, ref, useId } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import { api } from '@/lib/api';
import { assistantFor } from '@/lib/assistant';
import { useRequest } from '@/lib/request';

/** Lets the assistant fill in a form from a scan. Shows nothing while it's off. */
const props = defineProps<{ job: 'invoices' | 'prescriptions'; path: string; label: string }>();
// Each page knows what its own kind of document gives...
const emit = defineEmits<{ read: [data: never, file: File] }>();
const { busy, error, run } = useRequest();
const provider = ref<string>();
const done = ref(false);
const id = useId();

onMounted(async () => (provider.value = await assistantFor(props.job)));

async function read(event: Event) {
    const input = event.target as HTMLInputElement;
    const file = input.files![0];
    if (!file) {
        return;
    }
    const body = new FormData();
    body.append('document', file);
    done.value = false;
    done.value = await run(async () => {
        emit('read', (await api<{ data: never }>('POST', `/assistant/${props.path}`, body)).data, file);
    });
    input.value = '';
}
</script>

<template>
    <div v-if="provider" class="grid gap-2 rounded-md border border-dashed p-3 text-sm">
        <label :for="id" class="font-medium">{{ label }}</label>
        <input :id="id" type="file" accept="application/pdf,image/jpeg,image/png" :disabled="busy" :aria-describedby="`${id}-note`" @change="read" />
        <p :id="`${id}-note`" class="text-muted-foreground">PDF, JPG or PNG up to 4 MB. It is sent to {{ provider }} to be read. Nothing is saved until you save the form.</p>
        <p role="status">
            <template v-if="busy">Reading… This can take a minute. You can go on filling in the form.</template>
            <strong v-else-if="done" class="font-medium">It can misread. Check every field against the paper.</strong>
        </p>
        <ErrorNote :message="error" />
    </div>
</template>

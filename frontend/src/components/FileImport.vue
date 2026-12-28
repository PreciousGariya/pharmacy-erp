<script lang="ts">
export interface Preview {
    count: number;
    sample: object[];
    problem_count: number;
    problems: { line: number; column: string; message: string }[];
}
</script>

<script setup lang="ts">
import { computed, ref, shallowRef, useId, watch } from 'vue';
import ModalForm from '@/components/ModalForm.vue';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { useRequest } from '@/lib/request';

/** Sends a CSV file: shows what is wrong with it first, then takes all of its lines or none. */
const open = defineModel<boolean>('open', { required: true });
const props = defineProps<{
    title: string;
    description: string;
    /** What a line is, in the plural. */
    of: string;
    template: string;
    previewPath: string;
    path: string;
    verb: string;
    /** The headings of the first lines. */
    columns: string[];
}>();
const emit = defineEmits<{ added: [count: number] }>();
defineSlots<{
    /** What to choose before the file. */
    default(): unknown;
    help(): unknown;
    summary(props: { preview: Preview }): unknown;
    row(props: { item: object }): unknown;
}>();

const { busy, error, fields, run } = useRequest();
const file = ref<File>();
const preview = shallowRef<Preview>();
const id = useId();
let key = '';

const ready = computed(() => preview.value?.problem_count === 0);
const message = computed(() => fields.value.file?.join(' ') ?? error.value);

function form() {
    const body = new FormData();
    body.append('file', file.value!);
    return body;
}

async function choose(event: Event) {
    const input = event.target as HTMLInputElement;
    file.value = input.files![0];
    // Choosing the same file again, after correcting it, must check it again...
    input.value = '';
    await check();
}

async function check() {
    preview.value = undefined;
    if (file.value) {
        key = newKey();
        await run(async () => {
            preview.value = (await api<{ data: Preview }>('POST', props.previewPath, form())).data;
        });
    }
}

// Another choice above the file can change what is wrong with it...
watch(() => props.previewPath, check);
watch(open, () => {
    file.value = undefined;
    preview.value = undefined;
    error.value = '';
    fields.value = {};
});

async function submit() {
    if (!ready.value) {
        return;
    }
    const count = preview.value!.count;
    if (await run(() => api('POST', props.path, form(), key))) {
        open.value = false;
        emit('added', count);
    }
}
</script>

<template>
    <ModalForm
        v-model:open="open"
        wide
        :title
        :description
        :error="message"
        :busy="busy || !ready"
        :submit-label="ready ? `${verb} ${preview!.count} ${of}` : `${verb} ${of}`"
        @submit="submit"
    >
        <slot />
        <div class="grid gap-2 text-sm">
            <p>
                Fill in the
                <a class="underline" :href="template" download>template</a> and remove its examples.
                <slot name="help" />
            </p>
            <label :for="id" class="font-medium">CSV file</label>
            <input :id="id" type="file" accept=".csv,text/csv" :disabled="busy" :aria-describedby="`${id}-note`" @change="choose" />
            <p :id="`${id}-note`" class="text-muted-foreground">Up to 2,000 {{ of }} and 2 MB. Nothing is added before you confirm.</p>
        </div>

        <p role="status" class="text-sm">
            <template v-if="busy">{{ ready ? 'Sending…' : 'Checking…' }}</template>
            <template v-else-if="preview && !ready">
                {{ file!.name }}: {{ preview.problem_count }}
                {{ preview.problem_count === 1 ? 'problem' : 'problems' }} in {{ preview.count }} {{ of }}. Correct the
                file and choose it again.
            </template>
            <template v-else-if="preview">
                {{ file!.name }}: {{ preview.count }} {{ of }}, no problems.
                <slot name="summary" :preview />
            </template>
        </p>

        <div v-if="preview?.problem_count" tabindex="0" role="region" aria-label="Problems" class="max-h-72 overflow-auto">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Line</TableHead>
                        <TableHead>Column</TableHead>
                        <TableHead>Problem</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(problem, index) in preview.problems" :key="index">
                        <TableCell>{{ problem.line }}</TableCell>
                        <TableCell>{{ problem.column }}</TableCell>
                        <TableCell class="whitespace-normal">{{ problem.message }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="preview.problem_count > preview.problems.length" class="text-sm">
                These are the first {{ preview.problems.length }}.
            </p>
        </div>
        <div v-else-if="preview" tabindex="0" role="region" :aria-label="`First ${of}`" class="max-h-72 overflow-auto">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead v-for="name in columns" :key="name">{{ name }}</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(item, index) in preview.sample" :key="index">
                        <slot name="row" :item />
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="preview.count > preview.sample.length" class="text-sm">
                These are the first {{ preview.sample.length }}.
            </p>
        </div>
    </ModalForm>
</template>

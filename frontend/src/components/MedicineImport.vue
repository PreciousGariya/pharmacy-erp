<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import ModalForm from '@/components/ModalForm.vue';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api, newKey } from '@/lib/api';
import { packName, words } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Medicine } from '@/lib/types';

/** Adds many medicines from a CSV file: shows what is wrong with it first, then adds all of them or none. */
const open = defineModel<boolean>('open', { required: true });
const emit = defineEmits<{ added: [count: number] }>();

interface Preview {
    count: number;
    unclassified: number;
    sample: Pick<Medicine, 'sku' | 'name' | 'classification' | 'units'>[];
    problem_count: number;
    problems: { line: number; column: string; message: string }[];
}

const { busy, error, fields, run } = useRequest();
const file = ref<File>();
const preview = ref<Preview>();
const id = useId();
let key = '';

const ready = computed(() => preview.value?.problem_count === 0);
const message = computed(() => fields.value.file?.join(' ') ?? error.value);

function form() {
    const body = new FormData();
    body.append('file', file.value!);
    return body;
}

async function check(event: Event) {
    const input = event.target as HTMLInputElement;
    file.value = input.files![0];
    // Choosing the same file again, after correcting it, must check it again...
    input.value = '';
    preview.value = undefined;
    if (file.value) {
        key = newKey();
        await run(async () => {
            preview.value = (await api<{ data: Preview }>('POST', '/medicines/import-preview', form())).data;
        });
    }
}

async function submit() {
    if (!ready.value) {
        return;
    }
    const count = preview.value!.count;
    if (await run(() => api('POST', '/medicines/imports', form(), key))) {
        open.value = false;
        preview.value = undefined;
        emit('added', count);
    }
}
</script>

<template>
    <ModalForm
        v-model:open="open"
        wide
        title="Import medicines"
        description="Adds new medicines from a CSV file. It never changes the ones you have."
        :error="message"
        :busy="busy || !ready"
        :submit-label="ready ? `Add ${preview!.count} medicines` : 'Add medicines'"
        @submit="submit"
    >
        <div class="grid gap-2 text-sm">
            <p>
                Fill in the
                <a class="underline" href="/medicine-import-template.csv" download>template</a>, one medicine per line,
                and remove its examples. Each pack says how many base units it holds.
            </p>
            <label :for="id" class="font-medium">CSV file</label>
            <input :id="id" type="file" accept=".csv,text/csv" :disabled="busy" :aria-describedby="`${id}-note`" @change="check" />
            <p :id="`${id}-note`" class="text-muted-foreground">Up to 2,000 medicines and 2 MB. Nothing is added before you confirm.</p>
        </div>

        <p role="status" class="text-sm">
            <template v-if="busy">{{ ready ? 'Adding…' : 'Checking…' }}</template>
            <template v-else-if="preview && !ready">
                {{ file!.name }}: {{ preview.problem_count }}
                {{ preview.problem_count === 1 ? 'problem' : 'problems' }} in {{ preview.count }} medicines. Correct the
                file and choose it again.
            </template>
            <template v-else-if="preview">
                {{ file!.name }}: {{ preview.count }} medicines, no problems.
                <template v-if="preview.unclassified">
                    {{ preview.unclassified }} without a class can’t be sold until a pharmacist sets it.
                </template>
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
        <div v-else-if="preview" tabindex="0" role="region" aria-label="First medicines" class="max-h-72 overflow-auto">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>SKU</TableHead>
                        <TableHead>Name</TableHead>
                        <TableHead>Packs</TableHead>
                        <TableHead>Class</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="medicine in preview.sample" :key="medicine.sku">
                        <TableCell>{{ medicine.sku }}</TableCell>
                        <TableCell class="whitespace-normal">{{ medicine.name }}</TableCell>
                        <TableCell>{{ medicine.units.map(packName).join(', ') }}</TableCell>
                        <TableCell>{{ words(medicine.classification) }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="preview.count > preview.sample.length" class="text-sm">
                These are the first {{ preview.sample.length }}.
            </p>
        </div>
    </ModalForm>
</template>

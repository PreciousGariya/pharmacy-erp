<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import { useRoute } from 'vue-router';
import DocumentReader from '@/components/DocumentReader.vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicineChoice from '@/components/MedicineChoice.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { formatDate, optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Medicine, Prescription } from '@/lib/types';
import { useSession } from '@/stores/session';

/** What the assistant read. Every field may be missing. */
interface Reading {
    patient_name: string | null;
    patient_address: string | null;
    prescriber_name: string | null;
    prescriber_registration: string | null;
    issued_on: string | null;
    items: { written: string | null; dosage: string | null; quantity: number | null; medicines: Medicine[] }[];
}

const session = useSession();
const search = ref(String(useRoute().query.search ?? ''));
const list = useList<Prescription>(() => `/prescriptions?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
const decision = useRequest();
const save = useRequest();
const { fields } = save;
const open = ref(false);
let key = '';
const form = reactive({
    patient_name: '',
    patient_address: '',
    prescriber_name: '',
    prescriber_registration: '',
    issued_on: '',
    notes: '',
    items: [] as { medicine: Medicine; quantity: string; dosage: string; written?: string }[],
});
/** Read from the paper, and waiting for a person to say which medicine each one is. */
const unclear = ref<Reading['items']>([]);
const paper = ref<File>();

function fillIn(reading: Reading, file: File) {
    for (const field of ['patient_name', 'patient_address', 'prescriber_name', 'prescriber_registration', 'issued_on'] as const) {
        form[field] ||= reading[field] ?? '';
    }
    unclear.value.push(...reading.items);
    paper.value = file;
}

function settle(index: number, medicine: Medicine) {
    const [item] = unclear.value.splice(index, 1);
    form.items.push({ medicine, quantity: String(item!.quantity ?? ''), dosage: item!.dosage ?? '', written: item!.written ?? '' });
}
onMounted(list.load);

function start() {
    key = newKey();
    save.error.value = '';
    fields.value = {};
    Object.assign(form, { patient_name: '', patient_address: '', prescriber_name: '', prescriber_registration: '', issued_on: '', notes: '', items: [] });
    unclear.value = [];
    paper.value = undefined;
    open.value = true;
}

async function submit() {
    if (unclear.value.length) {
        save.error.value = 'Say which medicine each line of the paper is, or leave it out.';
        return;
    }
    const body = {
        patient_name: form.patient_name,
        patient_address: optional(form.patient_address),
        prescriber_name: form.prescriber_name,
        prescriber_registration: optional(form.prescriber_registration),
        issued_on: form.issued_on,
        notes: optional(form.notes),
        items: form.items.map((item) => ({
            medicine_id: item.medicine.id,
            quantity: Number(item.quantity),
            dosage: optional(item.dosage),
        })),
    };
    let id = 0;
    const saved = await save.run(async () => {
        id = (await api<{ data: { id: number } }>('POST', '/prescriptions', body, key)).data.id;
    });
    if (saved) {
        open.value = false;
        // The paper that was read becomes the scan. If that fails, the message says so and it can be added by hand...
        if (paper.value) {
            await sendScan(id, paper.value);
        }
        await list.load();
    }
}

async function addScan(prescription: Prescription, event: Event) {
    const input = event.target as HTMLInputElement;
    if (await sendScan(prescription.id, input.files![0]!)) {
        await list.load();
    }
    input.value = '';
}

function sendScan(id: number, file: File) {
    const body = new FormData();
    body.append('scan', file);

    return decision.run(() => api('POST', `/prescriptions/${id}/scans`, body));
}

async function decide(prescription: Prescription, verify: boolean) {
    await decision.run(() => api('POST', `/prescriptions/${prescription.id}/decision`, { verify }));
    await list.load();
}
</script>

<template>
    <PageHeader title="Prescriptions" description="A pharmacist checks each record against the original before anything is dispensed.">
        <Button v-if="session.here('prescriptions.dispense')" @click="start">Record prescription</Button>
    </PageHeader>
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Number or patient" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ErrorNote :message="decision.error.value" class="mb-4" />
    <ListState :items :busy :error :next empty="No prescriptions found." @more="list.more">
        <ul class="divide-y">
            <li v-for="prescription in items" :key="prescription.id" class="grid gap-2 p-4 sm:grid-cols-[1fr_auto]">
                <div>
                    <h2 class="font-medium">
                        {{ prescription.number }}, {{ prescription.patient_name }}
                        <Badge :variant="prescription.status === 'recorded' ? 'default' : 'secondary'">{{ words(prescription.status) }}</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        {{ prescription.prescriber_name }}<template v-if="prescription.prescriber_registration"> ({{ prescription.prescriber_registration }})</template>,
                        {{ formatDate(prescription.issued_on) }}<template v-if="prescription.notes">. {{ prescription.notes }}</template>
                    </p>
                    <ul class="mt-2 text-sm">
                        <li v-for="item in prescription.items" :key="item.id">
                            {{ item.medicine }}: {{ item.dispensed }} of {{ item.quantity }} {{ item.base_unit }} dispensed<template v-if="item.dosage">, {{ item.dosage }}</template>
                        </li>
                    </ul>
                    <div class="mt-2 flex flex-wrap items-center gap-3 text-sm">
                        <a
                            v-for="(scan, index) in prescription.scans"
                            :key="scan.id"
                            :href="`/api/v1/prescription-scans/${scan.id}`"
                            target="_blank"
                            rel="noopener"
                            class="underline underline-offset-4"
                        >
                            Scan {{ index + 1 }}<span class="sr-only"> of {{ prescription.number }}, in a new tab</span>
                        </a>
                        <label v-if="session.here('prescriptions.dispense') && prescription.status !== 'rejected'" class="grid gap-1">
                            <span>Add a scan<span class="sr-only"> to {{ prescription.number }}</span> (PDF, JPG or PNG up to 4 MB)</span>
                            <input type="file" accept="application/pdf,image/jpeg,image/png" :disabled="decision.busy.value" @change="addScan(prescription, $event)" />
                        </label>
                    </div>
                </div>
                <div v-if="session.here('prescriptions.verify') && prescription.status !== 'rejected'" class="flex items-start gap-2">
                    <Button
                        v-if="prescription.status === 'recorded'"
                        size="sm"
                        :disabled="decision.busy.value"
                        :aria-label="`Verify ${prescription.number}`"
                        @click="decide(prescription, true)"
                    >
                        Verify
                    </Button>
                    <Button size="sm" variant="outline" :disabled="decision.busy.value" :aria-label="`Reject ${prescription.number}`" @click="decide(prescription, false)">
                        Reject
                    </Button>
                </div>
            </li>
        </ul>
    </ListState>

    <ModalForm
        v-model:open="open"
        wide
        title="Record prescription"
        description="Copy it exactly as written. Nothing may be substituted."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <DocumentReader job="prescriptions" path="prescription-readings" label="Fill in from a scan" @read="fillIn" />
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.patient_name" label="Patient" maxlength="255" required autocomplete="off" :errors="fields.patient_name" />
            <FormField v-model="form.issued_on" label="Date on the prescription" type="date" required :errors="fields.issued_on" />
            <FormField v-model="form.prescriber_name" label="Prescriber" maxlength="255" required :errors="fields.prescriber_name" />
            <FormField v-model="form.prescriber_registration" label="Registration number" maxlength="100" />
        </div>
        <FormField v-model="form.patient_address" label="Patient’s address" maxlength="500" autocomplete="off" />
        <MedicineChoice
            v-for="(item, index) in unclear"
            :key="`${index}-${item.written}`"
            :written="item.written ?? 'something unreadable'"
            :suggestions="item.medicines"
            @choose="(medicine) => settle(index, medicine)"
            @skip="unclear.splice(index, 1)"
        />
        <MedicinePicker label="Add a medicine" @select="(medicine) => form.items.push({ medicine, quantity: '', dosage: '' })" />
        <fieldset v-for="(item, index) in form.items" :key="item.medicine.id" class="grid gap-3 rounded-md border p-3 sm:grid-cols-[1fr_2fr_auto] sm:items-end">
            <legend class="px-1 text-sm font-medium">
                {{ item.medicine.name }}<span v-if="item.written" class="font-normal text-muted-foreground">, on the paper “{{ item.written }}”</span>
            </legend>
            <FormField v-model="item.quantity" :label="`Quantity (${item.medicine.base_unit})`" type="number" min="1" required />
            <FormField v-model="item.dosage" label="Dosage as written" maxlength="255" />
            <Button type="button" variant="ghost" :aria-label="`Remove ${item.medicine.name}`" @click="form.items.splice(index, 1)">Remove</Button>
        </fieldset>
        <FormField v-model="form.notes" label="Notes" maxlength="500" />
    </ModalForm>
</template>

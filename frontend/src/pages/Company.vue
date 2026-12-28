<script setup lang="ts">
import { onMounted, reactive, ref, useId } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { optional } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Company } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const load = useRequest();
const save = useRequest();
const upload = useRequest();
const loaded = ref(false);
const saved = ref('');
const logo = ref<number | null>(null);
const noteId = useId();
const logoId = useId();
const form = reactive({
    name: '',
    legal_name: '',
    address: '',
    phone: '',
    email: '',
    website: '',
    gstin: '',
    pan: '',
    registration_number: '',
    invoice_note: '',
});

function show(company: Company) {
    logo.value = company.logo_id;
    for (const key of Object.keys(form) as (keyof typeof form)[]) {
        form[key] = company[key] ?? '';
    }
}

onMounted(() =>
    load.run(async () => {
        show((await api<{ data: Company }>('GET', '/company')).data);
        loaded.value = true;
    }),
);

async function submit() {
    saved.value = '';
    const body = Object.fromEntries(Object.entries(form).map(([key, value]) => [key, optional(value)]));
    const done = await save.run(async () => {
        show((await api<{ data: Company }>('PUT', '/company', { ...body, name: form.name })).data);
        // The menu shows the name and logo too...
        await session.load();
    });
    if (done) {
        saved.value = 'Saved. New invoices show it.';
    }
}

/** Only the logo changes, so what is typed but not saved stays. */
const changeLogo = (method: 'POST' | 'DELETE', body?: FormData) =>
    upload.run(async () => {
        saved.value = '';
        logo.value = (await api<{ data: Company }>(method, '/company/logo', body)).data.logo_id;
        await session.load();
        saved.value = logo.value ? 'Logo changed.' : 'Logo removed.';
    });

function choose(event: Event) {
    const input = event.target as HTMLInputElement;
    const body = new FormData();
    body.append('logo', input.files![0]!);
    input.value = '';
    void changeLogo('POST', body);
}
</script>

<template>
    <PageHeader title="Company" description="What your invoices say about you. Invoices you already made don’t change." />
    <ErrorNote :message="load.error.value" />
    <p v-if="!loaded && load.busy.value" role="status">Loading…</p>
    <div v-if="loaded" class="grid max-w-3xl gap-6">
        <section aria-labelledby="logo-heading" class="rounded-lg border bg-card p-4 md:p-6">
            <h2 id="logo-heading" class="font-semibold">Logo</h2>
            <div class="mt-4 flex flex-wrap items-center gap-6">
                <div class="grid size-28 shrink-0 place-items-center rounded-md border bg-white p-2 text-sm text-neutral-600">
                    <img v-if="logo" :src="`/api/v1/company/logos/${logo}`" :alt="`Logo of ${form.name}`" class="max-h-full max-w-full object-contain" />
                    <template v-else>No logo</template>
                </div>
                <div class="grid gap-2 text-sm">
                    <label :for="logoId" class="font-medium">{{ logo ? 'Replace the logo' : 'Choose a logo' }}</label>
                    <input :id="logoId" type="file" accept=".png,.jpg,.jpeg,image/png,image/jpeg" :disabled="upload.busy.value" :aria-describedby="`${logoId}-note`" @change="choose" />
                    <p :id="`${logoId}-note`" class="text-muted-foreground">PNG or JPG up to 1 MB.</p>
                    <Button v-if="logo" type="button" variant="outline" size="sm" class="justify-self-start" :disabled="upload.busy.value" @click="changeLogo('DELETE')">
                        Remove logo
                    </Button>
                </div>
            </div>
            <ErrorNote :message="upload.fields.value.logo?.join(' ') ?? upload.error.value" class="mt-4" />
        </section>

        <form class="grid gap-6" @submit.prevent="submit">
            <section aria-labelledby="details-heading" class="rounded-lg border bg-card p-4 md:p-6">
                <h2 id="details-heading" class="font-semibold">Details</h2>
                <div class="mt-4 grid gap-4 sm:grid-cols-2">
                    <FormField v-model="form.name" label="Company name" maxlength="255" required :errors="save.fields.value.name" />
                    <FormField v-model="form.legal_name" label="Legal name" maxlength="255" hint="If it differs from the name above." :errors="save.fields.value.legal_name" />
                    <FormField v-model="form.address" class="sm:col-span-2" label="Registered address" maxlength="500" hint="Each branch also has its own." :errors="save.fields.value.address" />
                    <FormField v-model="form.phone" label="Phone" type="tel" maxlength="30" :errors="save.fields.value.phone" />
                    <FormField v-model="form.email" label="Email" type="email" maxlength="255" :errors="save.fields.value.email" />
                    <FormField v-model="form.website" label="Website" maxlength="255" :errors="save.fields.value.website" />
                </div>
            </section>

            <section aria-labelledby="tax-heading" class="rounded-lg border bg-card p-4 md:p-6">
                <h2 id="tax-heading" class="font-semibold">Tax and registration</h2>
                <p class="mt-1 text-sm text-muted-foreground">
                    We check how these numbers are written, not whether they are registered to you.
                </p>
                <div class="mt-4 grid gap-4 sm:grid-cols-2">
                    <FormField v-model="form.gstin" label="GSTIN" maxlength="15" hint="For branches without their own." :errors="save.fields.value.gstin" />
                    <FormField v-model="form.pan" label="PAN" maxlength="10" :errors="save.fields.value.pan" />
                    <FormField v-model="form.registration_number" label="Company registration number" maxlength="50" hint="Such as a CIN." :errors="save.fields.value.registration_number" />
                </div>
            </section>

            <section aria-labelledby="invoice-heading" class="rounded-lg border bg-card p-4 md:p-6">
                <h2 id="invoice-heading" class="font-semibold">Invoice</h2>
                <label :for="noteId" class="mt-4 block text-sm font-medium">Note at the end of each invoice</label>
                <textarea
                    :id="noteId"
                    v-model="form.invoice_note"
                    rows="3"
                    maxlength="500"
                    class="mt-1.5 w-full rounded-md border bg-transparent px-3 py-2 text-sm"
                    placeholder="Your return terms, or a thank-you"
                />
            </section>

            <ErrorNote :message="save.error.value" />
            <div class="flex items-center gap-4">
                <Button type="submit" :disabled="save.busy.value">Save</Button>
                <p role="status" class="text-sm">{{ saved }}</p>
            </div>
        </form>
    </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import { useRoute } from 'vue-router';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { money, optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Customer } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const mayEdit = session.here('sales.create') || session.here('payments.approve');
const mayGiveTerms = session.here('payments.approve');
const mayOpen = session.here('payments.collect') || session.here('payments.approve');
const search = ref(String(useRoute().query.search ?? ''));
const list = useList<Customer>(() => `/customers?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
const save = useRequest();
const { fields } = save;
const open = ref(false);
const editing = ref<Customer>();
const form = reactive({
    name: '',
    phone: '',
    email: '',
    gstin: '',
    address: '',
    credit_limit: '0',
    kind: 'retail' as Customer['kind'],
    drug_licence: '',
    licence_valid_until: '',
    credit_days: '0' as string | number,
    status: 'active' as Customer['status'],
});

onMounted(list.load);

function edit(customer?: Customer) {
    editing.value = customer;
    save.error.value = '';
    fields.value = {};
    Object.assign(form, {
        name: customer?.name ?? '',
        phone: customer?.phone ?? '',
        email: customer?.email ?? '',
        gstin: customer?.gstin ?? '',
        address: customer?.address ?? '',
        credit_limit: Number(customer?.credit_limit ?? 0).toFixed(2),
        kind: customer?.kind ?? 'retail',
        drug_licence: customer?.drug_licence ?? '',
        licence_valid_until: customer?.licence_valid_until ?? '',
        credit_days: customer?.credit_days ?? 0,
        status: customer?.status ?? 'active',
    });
    open.value = true;
}

async function submit() {
    const body = {
        ...form,
        phone: optional(form.phone),
        email: optional(form.email),
        gstin: optional(form.gstin),
        address: optional(form.address),
        drug_licence: optional(form.drug_licence),
        licence_valid_until: optional(form.licence_valid_until),
        credit_days: Number(form.credit_days),
    };
    const saved = await save.run(() =>
        editing.value ? api('PUT', `/customers/${editing.value.id}`, body) : api('POST', '/customers', body),
    );
    if (saved) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Customers" description="People and firms with an account. A walk-in needs none.">
        <Button v-if="mayEdit" @click="edit()">Add customer</Button>
    </PageHeader>
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Name or phone" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ListState :items :busy :error :next empty="No customers found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Name</TableHead>
                    <TableHead>Phone</TableHead>
                    <TableHead>Prices</TableHead>
                    <TableHead class="text-right">Owes</TableHead>
                    <TableHead class="text-right">Credit limit</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="customer in items" :key="customer.id">
                    <TableCell>
                        <RouterLink v-if="mayOpen" :to="`/customers/${customer.id}`" class="font-medium underline underline-offset-4">{{ customer.name }}</RouterLink>
                        <span v-else class="font-medium">{{ customer.name }}</span>
                    </TableCell>
                    <TableCell>{{ customer.phone ?? '—' }}</TableCell>
                    <TableCell>{{ words(customer.kind) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(customer.balance) }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ money(customer.credit_limit) }}</TableCell>
                    <TableCell>{{ words(customer.status) }}</TableCell>
                    <TableCell class="text-right">
                        <Button v-if="mayEdit" variant="outline" size="sm" :aria-label="`Edit ${customer.name}`" @click="edit(customer)">Edit</Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="editing ? `Edit ${editing.name}` : 'Add customer'"
        description="Shared by every branch. Don’t enter anything about their health."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <FormField v-model="form.name" label="Name" maxlength="255" required :errors="fields.name" />
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.phone" label="Phone" type="tel" maxlength="30" :errors="fields.phone" />
            <FormField v-model="form.email" label="Email" type="email" maxlength="255" :errors="fields.email" />
            <FormField v-model="form.gstin" label="GSTIN" maxlength="15" :errors="fields.gstin" />
            <FormField
                v-model="form.credit_limit"
                label="Credit limit"
                inputmode="decimal"
                required
                :disabled="!mayGiveTerms"
                hint="Set by an approver of payments."
                :errors="fields.credit_limit"
            />
            <FormField
                v-model="form.credit_days"
                label="Days to pay"
                type="number"
                min="0"
                max="365"
                required
                :disabled="!mayGiveTerms"
                :errors="fields.credit_days"
            />
            <SelectField
                v-model="form.kind"
                label="Prices"
                :disabled="!mayGiveTerms"
                :options="(['retail', 'wholesale'] as const).map((value) => ({ value, label: words(value) }))"
            />
            <template v-if="form.kind === 'wholesale'">
                <FormField
                    v-model="form.drug_licence"
                    label="Drug licence"
                    maxlength="100"
                    :disabled="!mayGiveTerms"
                    hint="Copied from the paper. Without one, nothing is sold wholesale."
                    :errors="fields.drug_licence"
                />
                <FormField v-model="form.licence_valid_until" label="Licence valid until" type="date" :disabled="!mayGiveTerms" />
            </template>
            <SelectField
                v-model="form.status"
                label="Status"
                :options="(['active', 'inactive'] as const).map((value) => ({ value, label: words(value) }))"
            />
        </div>
        <FormField v-model="form.address" label="Address" maxlength="500" :errors="fields.address" />
    </ModalForm>
</template>

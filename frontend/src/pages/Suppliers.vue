<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Supplier } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const search = ref('');
const list = useList<Supplier>(() => `/suppliers?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
const save = useRequest();
const { fields } = save;
const open = ref(false);
const editing = ref<Supplier>();
const form = reactive({
    name: '',
    gstin: '',
    drug_licence: '',
    phone: '',
    email: '',
    address: '',
    credit_days: '30' as string | number,
    status: 'active' as Supplier['status'],
});

onMounted(list.load);

function edit(supplier?: Supplier) {
    editing.value = supplier;
    save.error.value = '';
    fields.value = {};
    Object.assign(form, {
        name: supplier?.name ?? '',
        gstin: supplier?.gstin ?? '',
        drug_licence: supplier?.drug_licence ?? '',
        phone: supplier?.phone ?? '',
        email: supplier?.email ?? '',
        address: supplier?.address ?? '',
        credit_days: supplier?.credit_days ?? 30,
        status: supplier?.status ?? 'active',
    });
    open.value = true;
}

async function submit() {
    const body = {
        ...form,
        gstin: optional(form.gstin),
        drug_licence: optional(form.drug_licence),
        phone: optional(form.phone),
        email: optional(form.email),
        address: optional(form.address),
        credit_days: Number(form.credit_days),
    };
    const saved = await save.run(() =>
        editing.value ? api('PUT', `/suppliers/${editing.value.id}`, body) : api('POST', '/suppliers', body),
    );
    if (saved) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Suppliers">
        <Button v-if="session.here('purchase.create')" @click="edit()">Add supplier</Button>
    </PageHeader>
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Name or GSTIN" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ListState :items :busy :error :next empty="No suppliers found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Name</TableHead>
                    <TableHead>GSTIN</TableHead>
                    <TableHead>Contact</TableHead>
                    <TableHead>Credit</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="supplier in items" :key="supplier.id">
                    <TableCell>
                        <RouterLink
                            v-if="session.here('payments.approve')"
                            :to="`/suppliers/${supplier.id}`"
                            class="font-medium underline underline-offset-4"
                        >
                            {{ supplier.name }}
                        </RouterLink>
                        <span v-else class="font-medium">{{ supplier.name }}</span>
                    </TableCell>
                    <TableCell>{{ supplier.gstin ?? '—' }}</TableCell>
                    <TableCell>{{ supplier.phone ?? supplier.email ?? '—' }}</TableCell>
                    <TableCell>{{ supplier.credit_days }} days</TableCell>
                    <TableCell>{{ words(supplier.status) }}</TableCell>
                    <TableCell class="text-right">
                        <Button
                            v-if="session.here('purchase.create')"
                            variant="outline"
                            size="sm"
                            :aria-label="`Edit ${supplier.name}`"
                            @click="edit(supplier)"
                        >
                            Edit
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="editing ? `Edit ${editing.name}` : 'Add supplier'"
        description="Shared by every branch."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <FormField v-model="form.name" label="Name" maxlength="255" required :errors="fields.name" />
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField v-model="form.gstin" label="GSTIN" maxlength="15" :errors="fields.gstin" />
            <FormField v-model="form.drug_licence" label="Drug licence" maxlength="100" :errors="fields.drug_licence" />
            <FormField v-model="form.phone" label="Phone" maxlength="30" :errors="fields.phone" />
            <FormField v-model="form.email" label="Email" type="email" maxlength="255" :errors="fields.email" />
            <FormField v-model="form.credit_days" label="Credit (days)" type="number" min="0" max="365" required :errors="fields.credit_days" />
            <SelectField
                v-model="form.status"
                label="Status"
                :options="[
                    { value: 'active', label: 'Active' },
                    { value: 'inactive', label: 'Inactive' },
                ]"
            />
        </div>
        <FormField v-model="form.address" label="Address" maxlength="500" :errors="fields.address" />
    </ModalForm>
</template>

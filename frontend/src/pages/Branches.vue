<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { optional } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Branch } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const list = useRequest();
const save = useRequest();
const branches = ref<Branch[]>();
const open = ref(false);
const editing = ref<Branch>();
const billing = (branch?: Branch) => ({
    phone: branch?.phone ?? '',
    gstin: branch?.gstin ?? '',
    drug_licence: branch?.drug_licence ?? '',
    invoice_prefix: branch?.invoice_prefix ?? '',
    discount_limit: branch?.discount_limit ?? '0',
});
const form = reactive({ code: '', name: '', address: '', status: 'active' as Branch['status'], ...billing() });

const load = () =>
    list.run(async () => {
        branches.value = (await api<{ data: Branch[] }>('GET', '/branches')).data;
    });
onMounted(load);

function edit(branch?: Branch) {
    editing.value = branch;
    save.error.value = '';
    save.fields.value = {};
    Object.assign(form, {
        code: branch?.code ?? '',
        name: branch?.name ?? '',
        address: branch?.address ?? '',
        status: branch?.status ?? 'active',
        ...billing(branch),
    });
    open.value = true;
}

async function submit() {
    const { code, name, address, status } = form;
    const saved = await save.run(() =>
        editing.value
            ? api('PATCH', `/branches/${editing.value.id}`, {
                  name,
                  address: optional(address),
                  status,
                  phone: optional(form.phone),
                  gstin: optional(form.gstin),
                  drug_licence: optional(form.drug_licence),
                  invoice_prefix: optional(form.invoice_prefix),
                  discount_limit: form.discount_limit,
              })
            : api('POST', '/branches', { code, name, address }),
    );
    if (saved) {
        open.value = false;
        // The branch switcher in the header shows these too...
        await Promise.all([load(), session.load()]);
    }
}
</script>

<template>
    <PageHeader title="Branches" description="Every location of your organization.">
        <Button @click="edit()">Add branch</Button>
    </PageHeader>
    <ErrorNote :message="list.error.value" />
    <p v-if="!branches && list.busy.value" role="status">Loading branches…</p>
    <div v-if="branches" class="rounded-lg border bg-card">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Code</TableHead>
                    <TableHead>Name</TableHead>
                    <TableHead>Address</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="branch in branches" :key="branch.id">
                    <TableCell class="font-medium">{{ branch.code }}</TableCell>
                    <TableCell>{{ branch.name }}</TableCell>
                    <TableCell class="whitespace-normal">{{ branch.address ?? '—' }}</TableCell>
                    <TableCell>
                        <Badge :variant="branch.status === 'active' ? 'secondary' : 'outline'">
                            {{ branch.status === 'active' ? 'Active' : 'Inactive' }}
                        </Badge>
                    </TableCell>
                    <TableCell class="text-right">
                        <Button variant="outline" size="sm" :aria-label="`Edit ${branch.name}`" @click="edit(branch)">
                            Edit
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>

    <Dialog v-model:open="open">
        <DialogContent class="max-h-[92vh] overflow-y-auto">
            <form class="grid gap-4" @submit.prevent="submit">
                <DialogHeader>
                    <DialogTitle>{{ editing ? `Edit ${editing.name}` : 'Add branch' }}</DialogTitle>
                    <DialogDescription>
                        {{ editing ? 'The code can’t change.' : 'The code can’t change later.' }}
                    </DialogDescription>
                </DialogHeader>
                <ErrorNote :message="save.error.value" />
                <FormField
                    v-if="!editing"
                    v-model="form.code"
                    label="Code"
                    maxlength="20"
                    hint="Short and unique, such as NORTH."
                    required
                    :errors="save.fields.value.code"
                />
                <FormField
                    v-model="form.name"
                    label="Name"
                    maxlength="255"
                    required
                    :errors="save.fields.value.name"
                />
                <FormField
                    v-model="form.address"
                    label="Address"
                    maxlength="500"
                    :errors="save.fields.value.address"
                />
                <template v-if="editing">
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField v-model="form.phone" label="Phone" maxlength="30" :errors="save.fields.value.phone" />
                        <FormField v-model="form.gstin" label="GSTIN" maxlength="15" :errors="save.fields.value.gstin" />
                        <FormField v-model="form.drug_licence" label="Drug licence" maxlength="100" :errors="save.fields.value.drug_licence" />
                        <FormField
                            v-model="form.invoice_prefix"
                            label="Invoice prefix"
                            maxlength="4"
                            hint="Up to 4 letters or digits. Needed to sell."
                            :errors="save.fields.value.invoice_prefix"
                        />
                        <FormField
                            v-model="form.discount_limit"
                            label="Largest discount at the counter (%)"
                            inputmode="decimal"
                            required
                            :errors="save.fields.value.percent"
                        />
                    </div>
                </template>
                <label v-if="editing" class="grid gap-1.5 text-sm font-medium">
                    Status
                    <select v-model="form.status" class="select font-normal">
                        <option value="active">Active</option>
                        <option value="inactive">Inactive: nobody can work in it</option>
                    </select>
                </label>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Cancel</Button>
                    <Button type="submit" :disabled="save.busy.value">Save</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>

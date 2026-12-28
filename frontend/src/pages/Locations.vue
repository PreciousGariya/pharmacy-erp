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
import { words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Location } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const list = useList<Location>(() => '/locations');
const { items, next, busy, error } = list;
const save = useRequest();
const open = ref(false);
const editing = ref<Location>();
const form = reactive({
    code: '',
    name: '',
    storage: 'ambient' as Location['storage'],
    status: 'active' as Location['status'],
});

onMounted(list.load);

function edit(location?: Location) {
    editing.value = location;
    save.error.value = '';
    save.fields.value = {};
    Object.assign(form, { code: '', name: '', storage: 'ambient', status: 'active' }, location);
    open.value = true;
}

async function submit() {
    const { code, name, storage, status } = form;
    const saved = await save.run(() =>
        editing.value
            ? api('PATCH', `/locations/${editing.value.id}`, { name, storage, status })
            : api('POST', '/locations', { code, name, storage }),
    );
    if (saved) {
        open.value = false;
        await list.load();
    }
}
</script>

<template>
    <PageHeader title="Locations" :description="`Shelves, racks and fridges in ${session.branch?.name}.`">
        <Button v-if="session.here('inventory.approve')" @click="edit()">Add location</Button>
    </PageHeader>
    <ListState :items :busy :error :next empty="No locations yet.">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Code</TableHead>
                    <TableHead>Name</TableHead>
                    <TableHead>Storage</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="location in items" :key="location.id">
                    <TableCell class="font-medium">{{ location.code }}</TableCell>
                    <TableCell>{{ location.name }}</TableCell>
                    <TableCell>{{ words(location.storage) }}</TableCell>
                    <TableCell>{{ words(location.status) }}</TableCell>
                    <TableCell class="text-right">
                        <Button
                            v-if="session.here('inventory.approve')"
                            variant="outline"
                            size="sm"
                            :aria-label="`Edit ${location.name}`"
                            @click="edit(location)"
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
        :title="editing ? `Edit ${editing.name}` : 'Add location'"
        description="An inactive location keeps its stock, but none of it can be sold."
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <FormField v-if="!editing" v-model="form.code" label="Code" maxlength="20" required :errors="save.fields.value.code" />
        <FormField v-model="form.name" label="Name" maxlength="255" required :errors="save.fields.value.name" />
        <SelectField
            v-model="form.storage"
            label="Storage"
            :options="[
                { value: 'ambient', label: 'Ambient' },
                { value: 'refrigerated', label: 'Refrigerated' },
            ]"
        />
        <SelectField
            v-if="editing"
            v-model="form.status"
            label="Status"
            :options="[
                { value: 'active', label: 'Active' },
                { value: 'inactive', label: 'Inactive' },
            ]"
        />
    </ModalForm>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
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
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import type { Role } from '@/lib/types';
import { useSession } from '@/stores/session';

const session = useSession();
const list = useRequest();
const save = useRequest();
const roles = ref<Role[]>();
const permissions = ref<string[]>([]);
const open = ref(false);
const editing = ref<Role>();
const form = reactive({ name: '', permissions: [] as string[] });

/** Permissions by their area, such as `sales`. */
const groups = computed(() => Object.entries(Object.groupBy(permissions.value, (key) => key.split('.')[0]!)));
const words = (key: string) => key.split('.').slice(1).join(' ');

const load = () =>
    list.run(async () => {
        const answer = await api<{ data: Role[]; permissions: string[] }>('GET', '/roles');
        roles.value = answer.data;
        permissions.value = answer.permissions;
    });
onMounted(load);

function edit(role?: Role) {
    editing.value = role;
    save.error.value = '';
    save.fields.value = {};
    form.name = role?.name ?? '';
    form.permissions = [...(role?.permissions ?? [])];
    open.value = true;
}

async function submit() {
    const saved = await save.run(() =>
        editing.value ? api('PATCH', `/roles/${editing.value.id}`, form) : api('POST', '/roles', form),
    );
    if (saved) {
        open.value = false;
        await session.load();
        if (session.can('users.manage')) {
            await load();
        }
    }
}
</script>

<template>
    <PageHeader title="Roles" description="A role is a set of permissions you give to members.">
        <Button @click="edit()">Add role</Button>
    </PageHeader>
    <ErrorNote :message="list.error.value" />
    <p v-if="!roles && list.busy.value" role="status">Loading roles…</p>
    <ul v-if="roles" class="divide-y rounded-lg border bg-card">
        <li v-for="role in roles" :key="role.id" class="flex items-start justify-between gap-4 p-4">
            <div>
                <h2 class="font-medium">{{ role.name }}</h2>
                <ul class="mt-2 flex flex-wrap gap-1.5">
                    <li v-for="key in role.permissions" :key="key">
                        <Badge variant="secondary">{{ key }}</Badge>
                    </li>
                    <li v-if="!role.permissions.length" class="text-sm text-muted-foreground">No permissions</li>
                </ul>
            </div>
            <span v-if="role.locked" class="shrink-0 text-sm text-muted-foreground">Can’t be edited</span>
            <Button v-else variant="outline" size="sm" :aria-label="`Edit ${role.name}`" @click="edit(role)">
                Edit
            </Button>
        </li>
    </ul>

    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
            <form class="grid gap-4" @submit.prevent="submit">
                <DialogHeader>
                    <DialogTitle>{{ editing ? `Edit ${editing.name}` : 'Add role' }}</DialogTitle>
                    <DialogDescription>Changes apply at once to every member with this role.</DialogDescription>
                </DialogHeader>
                <ErrorNote :message="save.error.value" />
                <FormField
                    v-model="form.name"
                    label="Name"
                    maxlength="100"
                    required
                    :errors="save.fields.value.name"
                />
                <div class="grid gap-4 sm:grid-cols-3">
                    <fieldset v-for="[area, keys] in groups" :key="area">
                        <legend class="mb-1 text-sm font-medium capitalize">{{ area }}</legend>
                        <label v-for="key in keys" :key="key" class="flex items-center gap-2 py-0.5 text-sm">
                            <input v-model="form.permissions" type="checkbox" :value="key" class="accent-primary" />
                            {{ words(key) }}
                        </label>
                    </fieldset>
                </div>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Cancel</Button>
                    <Button type="submit" :disabled="save.busy.value">Save</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>

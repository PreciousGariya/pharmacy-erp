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
import { formatTime, optional, today } from '@/lib/format';
import { useRequest } from '@/lib/request';
import type { Assignment, Branch, Member, Role } from '@/lib/types';
import { useSession } from '@/stores/session';

interface MemberPage {
    data: Member[];
    next_after: number | null;
}

const session = useSession();
const zone = session.context!.tenant.timezone;
const list = useRequest();
const save = useRequest();
const members = ref<Member[]>();
const next = ref<number | null>(null);
const roles = ref<Role[]>([]);
const branches = ref<Branch[]>([]);
const open = ref(false);
const notice = ref('');
const editing = ref<Member>();
const form = reactive({
    name: '',
    email: '',
    status: 'active' as Member['status'],
    access_until: '',
    roles: [] as { role_id: number | null; branch_id: number | null }[],
});

const load = () =>
    list.run(async () => {
        const [page, roleList, branchList] = await Promise.all([
            api<MemberPage>('GET', '/members'),
            api<{ data: Role[] }>('GET', '/roles'),
            api<{ data: Branch[] }>('GET', '/branches'),
        ]);
        members.value = page.data;
        next.value = page.next_after;
        roles.value = roleList.data;
        branches.value = branchList.data;
    });
onMounted(load);

const more = () =>
    list.run(async () => {
        const page = await api<MemberPage>('GET', `/members?after=${next.value}`);
        members.value!.push(...page.data);
        next.value = page.next_after;
    });

const describe = ({ role_id, branch_id }: Assignment) => {
    const role = roles.value.find((item) => item.id === role_id)?.name ?? 'Unknown role';
    const branch = branches.value.find((item) => item.id === branch_id)?.name ?? 'another branch';

    return `${role}, ${branch_id === null ? 'all branches' : branch}`;
};

function edit(member?: Member) {
    editing.value = member;
    notice.value = '';
    save.error.value = '';
    save.fields.value = {};
    Object.assign(form, {
        name: member?.name ?? '',
        email: member?.email ?? '',
        status: member?.status ?? 'active',
        // The access ends when that day does, so the moment before it is still that day...
        access_until: member?.expires_at ? today(zone, Date.parse(member.expires_at) - 1) : '',
        roles: member?.roles.map((role) => ({ ...role })) ?? [{ role_id: null, branch_id: null }],
    });
    open.value = true;
}

async function submit() {
    const { name, email, status } = form;
    const access_until = optional(form.access_until);
    const chosen = form.roles.filter((role) => role.role_id !== null);
    const saved = await save.run(() =>
        editing.value
            ? api('PATCH', `/members/${editing.value.id}`, { name, status, roles: chosen, access_until })
            : api('POST', '/members', { name, email, roles: chosen, access_until }),
    );
    if (saved) {
        open.value = false;
        notice.value = editing.value
            ? `${name} is updated.`
            : `${name} is added. If the address is new here, we emailed a link to set a password.`;
        // Your own access may have changed, and with it the right to see this page...
        await session.load();
        if (session.can('users.manage')) {
            await load();
        }
    }
}
</script>

<template>
    <PageHeader title="Members" description="People who can sign in, and what they can do in each branch.">
        <Button @click="edit()">Add member</Button>
    </PageHeader>
    <p role="status" class="text-sm" :class="{ 'mb-4': notice }">{{ notice }}</p>
    <ErrorNote :message="list.error.value" />
    <p v-if="!members && list.busy.value" role="status">Loading members…</p>
    <div v-if="members" class="rounded-lg border bg-card">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Name</TableHead>
                    <TableHead>Email</TableHead>
                    <TableHead>Roles</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="member in members" :key="member.id">
                    <TableCell class="font-medium">{{ member.name }}</TableCell>
                    <TableCell>{{ member.email }}</TableCell>
                    <TableCell class="whitespace-normal">
                        <ul v-if="member.roles.length">
                            <li v-for="(role, index) in member.roles" :key="index">{{ describe(role) }}</li>
                        </ul>
                        <span v-else class="text-muted-foreground">No roles: can’t open anything</span>
                    </TableCell>
                    <TableCell>
                        <Badge :variant="member.status === 'active' ? 'secondary' : 'outline'">
                            {{ member.status === 'active' ? 'Active' : 'Disabled' }}
                        </Badge>
                        <span v-if="member.expires_at" class="block text-xs text-muted-foreground">Until {{ formatTime(member.expires_at, zone) }}</span>
                    </TableCell>
                    <TableCell class="text-right">
                        <Button variant="outline" size="sm" :aria-label="`Edit ${member.name}`" @click="edit(member)">
                            Edit
                        </Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
    <Button v-if="next" variant="outline" class="mt-4" :disabled="list.busy.value" @click="more">Show more</Button>

    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90vh] overflow-y-auto">
            <form class="grid gap-4" @submit.prevent="submit">
                <DialogHeader>
                    <DialogTitle>{{ editing ? `Edit ${editing.name}` : 'Add member' }}</DialogTitle>
                    <DialogDescription>
                        {{ editing ? editing.email : 'They sign in with this email address.' }}
                    </DialogDescription>
                </DialogHeader>
                <ErrorNote :message="save.error.value" />
                <FormField
                    v-model="form.name"
                    label="Name"
                    maxlength="255"
                    required
                    :errors="save.fields.value.name"
                />
                <FormField
                    v-if="!editing"
                    v-model="form.email"
                    label="Email"
                    type="email"
                    maxlength="255"
                    required
                    :errors="save.fields.value.email"
                />
                <fieldset class="grid gap-2">
                    <legend class="mb-1.5 text-sm font-medium">Roles</legend>
                    <div v-for="(role, index) in form.roles" :key="index" class="flex gap-2">
                        <select v-model="role.role_id" class="select" :aria-label="`Role ${index + 1}`">
                            <option :value="null">Choose a role…</option>
                            <option v-for="item in roles" :key="item.id" :value="item.id">{{ item.name }}</option>
                        </select>
                        <select v-model="role.branch_id" class="select" :aria-label="`Branch for role ${index + 1}`">
                            <option :value="null">All branches</option>
                            <option v-for="item in branches" :key="item.id" :value="item.id">{{ item.name }}</option>
                        </select>
                        <Button
                            type="button"
                            variant="ghost"
                            :aria-label="`Remove role ${index + 1}`"
                            @click="form.roles.splice(index, 1)"
                        >
                            Remove
                        </Button>
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        class="justify-self-start"
                        @click="form.roles.push({ role_id: null, branch_id: null })"
                    >
                        Add role
                    </Button>
                </fieldset>
                <FormField
                    v-model="form.access_until"
                    label="Access until"
                    type="date"
                    hint="For support or temporary staff. Empty for no end."
                />
                <label v-if="editing" class="grid gap-1.5 text-sm font-medium">
                    Status
                    <select v-model="form.status" class="select font-normal">
                        <option value="active">Active</option>
                        <option value="disabled">Disabled: loses access at once</option>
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

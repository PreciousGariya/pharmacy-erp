<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { formatDate, optional, words } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';

type Feature = 'hospital' | 'wholesale' | 'online_orders';

interface Plan {
    id: number;
    name: string;
    max_branches: number | null;
    max_members: number | null;
    features: Feature[];
    tenants: number;
}

interface Tenant {
    id: number;
    name: string;
    slug: string;
    mode: string;
    status: 'active' | 'suspended';
    plan_id: number | null;
    ends_on: string | null;
    branches: number;
    members: number;
    sales: number;
    online_orders: number;
}

const all: Feature[] = ['hospital', 'wholesale', 'online_orders'];
const search = ref('');
const list = useList<Tenant>(() => `/platform/tenants?search=${encodeURIComponent(search.value)}`);
const { items, next, busy, error } = list;
const planList = useRequest();
const plans = ref<Plan[]>([]);
const loadPlans = () =>
    planList.run(async () => {
        plans.value = (await api<{ data: Plan[] }>('GET', '/platform/plans')).data;
    });
onMounted(() => Promise.all([list.load(), loadPlans()]));
const planOf = (id: number | null) => plans.value.find((plan) => plan.id === id)?.name ?? 'No plan';

type Form = 'plan' | 'tenant' | 'standing';
const form = ref<Form>('plan');
const open = ref(false);
const save = useRequest();
const { fields } = save;
const plan = ref<Plan>();
const tenant = ref<Tenant>();
const input = reactive({
    name: '',
    max_branches: '' as string | number,
    max_members: '' as string | number,
    features: [] as Feature[],
    slug: '',
    mode: 'retail',
    timezone: 'Asia/Kolkata',
    branch_code: 'MAIN',
    branch_name: 'Main branch',
    admin_name: '',
    admin_email: '',
    plan_id: 0,
    status: 'active' as Tenant['status'],
    ends_on: '',
});

function start(next: Form, chosen?: Plan | Tenant) {
    form.value = next;
    plan.value = next === 'plan' ? (chosen as Plan) : undefined;
    tenant.value = next === 'standing' ? (chosen as Tenant) : undefined;
    save.error.value = '';
    fields.value = {};
    Object.assign(input, {
        name: plan.value?.name ?? '',
        max_branches: plan.value?.max_branches ?? '',
        max_members: plan.value?.max_members ?? '',
        features: [...(plan.value?.features ?? [])],
        slug: '',
        admin_name: '',
        admin_email: '',
        plan_id: tenant.value?.plan_id ?? plans.value[0]?.id ?? 0,
        status: tenant.value?.status ?? 'active',
        ends_on: tenant.value?.ends_on ?? '',
    });
    open.value = true;
}

const titles: Record<Form, () => [title: string, description: string]> = {
    plan: () => [plan.value ? `Edit ${plan.value.name}` : 'Add plan', 'A smaller plan deletes nothing. It only stops new branches, members and features.'],
    tenant: () => ['Add pharmacy', 'Its administrator gets an email with a link to set a password.'],
    standing: () => [`Plan of ${tenant.value?.name}`, 'Suspending blocks every sign-in to it at once, also at the counter. All data is kept.'],
};

const limit = (value: string | number) => (value === '' ? null : Number(value));

async function submit() {
    const actions: Record<Form, () => Promise<unknown>> = {
        plan: () => {
            const body = {
                name: input.name,
                max_branches: limit(input.max_branches),
                max_members: limit(input.max_members),
                features: input.features,
            };
            return plan.value ? api('PUT', `/platform/plans/${plan.value.id}`, body) : api('POST', '/platform/plans', body);
        },
        tenant: () => {
            const { name, slug, mode, timezone, branch_code, branch_name, admin_name, admin_email, plan_id } = input;
            const body = { name, slug, mode, timezone, branch_code, branch_name, admin_name, admin_email, plan_id };
            return api('POST', '/platform/tenants', body);
        },
        standing: () =>
            api('PUT', `/platform/tenants/${tenant.value!.id}`, {
                status: input.status,
                plan_id: input.plan_id,
                ends_on: optional(input.ends_on),
            }),
    };
    if (await save.run(actions[form.value])) {
        open.value = false;
        await Promise.all([list.load(), loadPlans()]);
    }
}
</script>

<template>
    <PageHeader title="Service" description="Pharmacies and their plans. This opens nobody’s records: it shows counts only.">
        <Button :disabled="!plans.length" @click="start('tenant')">Add pharmacy</Button>
    </PageHeader>
    <ErrorNote :message="planList.error.value" class="mb-4" />
    <section aria-labelledby="plans-title" class="mb-8">
        <div class="mb-2 flex items-center gap-3">
            <h2 id="plans-title" class="text-lg font-semibold">Plans</h2>
            <Button size="sm" variant="outline" @click="start('plan')">Add plan</Button>
        </div>
        <ul class="divide-y rounded-lg border bg-card text-sm">
            <li v-for="item in plans" :key="item.id" class="flex items-center gap-3 p-3">
                <p class="grow">
                    <strong class="font-medium">{{ item.name }}</strong>
                    <span class="block text-muted-foreground">
                        Branches: {{ item.max_branches ?? 'no limit' }}. Members: {{ item.max_members ?? 'no limit' }}.
                        {{ item.features.length ? item.features.map(words).join(', ') : 'No extra features' }}. Used by {{ item.tenants }}.
                    </span>
                </p>
                <Button size="sm" variant="outline" :aria-label="`Edit plan ${item.name}`" @click="start('plan', item)">Edit</Button>
            </li>
        </ul>
    </section>
    <h2 class="mb-2 text-lg font-semibold">Pharmacies</h2>
    <form class="mb-4 flex max-w-lg items-end gap-2" role="search" @submit.prevent="list.load">
        <FormField v-model="search" class="w-full" label="Search" type="search" placeholder="Name" />
        <Button type="submit" variant="outline">Search</Button>
    </form>
    <ListState :items :busy :error :next empty="No pharmacies found." @more="list.more">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Name</TableHead>
                    <TableHead>Plan</TableHead>
                    <TableHead class="text-right">Branches</TableHead>
                    <TableHead class="text-right">Members</TableHead>
                    <TableHead class="text-right">Sales, 30 days</TableHead>
                    <TableHead class="text-right">Online orders, 30 days</TableHead>
                    <TableHead><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="item in items" :key="item.id">
                    <TableCell>
                        <span class="font-medium">{{ item.name }}</span>
                        <Badge v-if="item.status === 'suspended'" variant="destructive" class="ml-2">Suspended</Badge>
                        <span class="block text-xs text-muted-foreground">{{ item.slug }}, {{ item.mode }}</span>
                    </TableCell>
                    <TableCell>{{ planOf(item.plan_id) }}<span v-if="item.ends_on" class="block text-xs text-muted-foreground">Until {{ formatDate(item.ends_on) }}</span></TableCell>
                    <TableCell class="text-right tabular-nums">{{ item.branches }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ item.members }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ item.sales }}</TableCell>
                    <TableCell class="text-right tabular-nums">{{ item.online_orders }}</TableCell>
                    <TableCell class="text-right">
                        <Button size="sm" variant="outline" :aria-label="`Change ${item.name}`" @click="start('standing', item)">Change</Button>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </ListState>

    <ModalForm
        v-model:open="open"
        :title="titles[form]()[0]"
        :description="titles[form]()[1]"
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <template v-if="form === 'plan'">
            <FormField v-model="input.name" label="Name" maxlength="100" required :errors="fields.name" />
            <div class="grid gap-4 sm:grid-cols-2">
                <FormField v-model="input.max_branches" label="Most branches" type="number" min="1" hint="Empty for no limit." />
                <FormField v-model="input.max_members" label="Most members" type="number" min="1" hint="Empty for no limit." />
            </div>
            <fieldset class="grid gap-2 text-sm">
                <legend class="mb-1 font-medium">Features</legend>
                <label v-for="feature in all" :key="feature" class="flex items-center gap-2">
                    <input v-model="input.features" type="checkbox" :value="feature" class="accent-primary" /> {{ words(feature) }}
                </label>
            </fieldset>
        </template>
        <template v-else>
            <template v-if="form === 'tenant'">
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField v-model="input.name" label="Pharmacy" maxlength="255" required :errors="fields.name" />
                    <FormField v-model="input.slug" label="Short name" maxlength="63" pattern="[a-z0-9\-]+" required hint="Lowercase letters, digits, hyphens." :errors="fields.slug" />
                    <SelectField v-model="input.mode" label="Type" :options="['retail', 'hospital', 'wholesale'].map((value) => ({ value, label: words(value) }))" />
                    <FormField v-model="input.timezone" label="Time zone" required :errors="fields.timezone" />
                    <FormField v-model="input.branch_code" label="First branch’s code" maxlength="20" required :errors="fields.branch_code" />
                    <FormField v-model="input.branch_name" label="First branch’s name" maxlength="255" required />
                    <FormField v-model="input.admin_name" label="Administrator" maxlength="255" required />
                    <FormField v-model="input.admin_email" label="Administrator’s email" type="email" maxlength="255" required :errors="fields.admin_email" />
                </div>
            </template>
            <SelectField v-model="input.plan_id" label="Plan" :options="plans.map(({ id, name }) => ({ value: id, label: name }))" :errors="fields.plan_id" />
            <template v-if="form === 'standing'">
                <FormField v-model="input.ends_on" label="Last day of the plan" type="date" hint="Empty for no end. Afterwards the pharmacy still works, but adds nothing." />
                <SelectField
                    v-model="input.status"
                    label="Status"
                    :options="[
                        { value: 'active', label: 'Active' },
                        { value: 'suspended', label: 'Suspended' },
                    ]"
                />
            </template>
        </template>
    </ModalForm>
</template>

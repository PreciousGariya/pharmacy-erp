<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { formatTime } from '@/lib/format';
import { useList } from '@/lib/list';
import { useRequest } from '@/lib/request';
import type { Medicine } from '@/lib/types';
import { useSession } from '@/stores/session';

interface Integration {
    id: number;
    name: string;
    key_id: string;
    status: 'active' | 'revoked';
    customer_id: number;
    heard_at: string | null;
    created_at: string;
}

const session = useSession();
const zone = session.context!.tenant.timezone;
const mayManage = session.here('integration.manage');
const mayMap = session.here('prescriptions.verify');
const list = useList<Integration>(() => '/integrations');
const { items, next, busy, error } = list;
onMounted(list.load);

type Form = 'connect' | 'renew' | 'revoke';
const form = ref<Form>('connect');
const open = ref(false);
const save = useRequest();
const chosen = ref<Integration>();
const name = ref('');
/** The only time the secret is shown. */
const issued = ref<{ key_id: string; secret: string }>();
const titles: Record<Form, () => [title: string, description: string, submit: string]> = {
    connect: () => ['Connect a hospital', 'It gets an account without credit. An approver of payments sets the limit.', 'Connect'],
    renew: () => [`New secret for ${chosen.value?.name}`, 'The present secret stops working at once.', 'Make a new secret'],
    revoke: () => [`Revoke ${chosen.value?.name}`, 'Its system is refused from now on. This can’t be undone.', 'Revoke'],
};

function start(next: Form, integration?: Integration) {
    form.value = next;
    chosen.value = integration;
    name.value = '';
    issued.value = undefined;
    save.error.value = '';
    open.value = true;
}

async function submit() {
    const path = `/integrations/${chosen.value?.id}`;
    const actions: Record<Form, () => Promise<unknown>> = {
        connect: async () => {
            issued.value = (await api<{ data: { key_id: string; secret: string } }>('POST', '/integrations', { name: name.value })).data;
        },
        renew: async () => {
            const { data } = await api<{ data: { secret: string } }>('POST', `${path}/secret`);
            issued.value = { key_id: chosen.value!.key_id, secret: data.secret };
        },
        revoke: () => api('POST', `${path}/revocation`),
    };
    if (await save.run(actions[form.value])) {
        open.value = false;
        await list.load();
    }
}

const mapping = ref<Integration>();
const codes = ref<{ code: string; medicine_id: number; medicine: string; mapped_by: string }[]>();
const map = useRequest();
const link = reactive({ code: '', medicine: undefined as Medicine | undefined });

const loadCodes = async () => {
    codes.value = (await api<{ data: typeof codes.value }>('GET', `/integrations/${mapping.value!.id}/medicines`)).data;
};

async function showCodes(integration: Integration) {
    mapping.value = integration;
    codes.value = undefined;
    Object.assign(link, { code: '', medicine: undefined });
    await map.run(loadCodes);
}

async function setCode(code: string, medicine_id: number | null) {
    const done = await map.run(async () => {
        await api('PUT', `/integrations/${mapping.value!.id}/medicines`, { code, medicine_id });
        await loadCodes();
    });
    if (done) {
        Object.assign(link, { code: '', medicine: undefined });
    }
}
</script>

<template>
    <PageHeader title="Hospital systems" description="Systems that send patients and orders to this branch and read its charges.">
        <Button v-if="mayManage" @click="start('connect')">Connect a hospital</Button>
    </PageHeader>
    <section v-if="issued" role="status" class="mb-4 grid gap-2 rounded-md border border-primary bg-card p-4 text-sm">
        <h2 class="font-medium">Give these to the hospital’s administrator now. The secret isn’t shown again.</h2>
        <dl class="grid gap-1 sm:grid-cols-[6rem_1fr] [&>dd]:break-all [&>dd]:font-mono">
            <dt>Key</dt>
            <dd>{{ issued.key_id }}</dd>
            <dt>Secret</dt>
            <dd>{{ issued.secret }}</dd>
        </dl>
        <Button size="sm" variant="outline" class="justify-self-start" @click="issued = undefined">I’ve stored them</Button>
    </section>
    <ListState :items :busy :error :next empty="No hospital is connected." @more="list.more">
        <ul class="divide-y">
            <li v-for="integration in items" :key="integration.id" class="flex flex-wrap items-start gap-3 p-4">
                <div class="grow">
                    <h2 class="font-medium">
                        {{ integration.name }}
                        <Badge v-if="integration.status === 'revoked'" variant="outline">Revoked</Badge>
                    </h2>
                    <p class="text-sm text-muted-foreground">
                        Key {{ integration.key_id }}. {{ integration.heard_at ? `Last message ${formatTime(integration.heard_at, zone)}` : 'No message yet' }}
                    </p>
                </div>
                <Button size="sm" variant="outline" :aria-label="`Medicine codes of ${integration.name}`" @click="showCodes(integration)">Medicine codes</Button>
                <template v-if="mayManage && integration.status === 'active'">
                    <Button size="sm" variant="outline" :aria-label="`New secret for ${integration.name}`" @click="start('renew', integration)">New secret</Button>
                    <Button size="sm" variant="ghost" :aria-label="`Revoke ${integration.name}`" @click="start('revoke', integration)">Revoke</Button>
                </template>
            </li>
        </ul>
    </ListState>

    <section v-if="mapping" aria-labelledby="codes-title" class="mt-6">
        <h2 id="codes-title" class="font-medium">What the codes of {{ mapping.name }} mean</h2>
        <p class="mb-3 text-sm text-muted-foreground">An order with a code that isn’t here is refused. A pharmacist sets them, because a wrong one dispenses a wrong medicine.</p>
        <ErrorNote :message="map.error.value" class="mb-3" />
        <ul v-if="codes?.length" class="mb-4 divide-y rounded-lg border bg-card text-sm">
            <li v-for="item in codes" :key="item.code" class="flex items-center gap-3 p-3">
                <span class="grow"><strong class="font-medium">{{ item.code }}</strong> is {{ item.medicine }}, set by {{ item.mapped_by }}</span>
                <Button v-if="mayMap && mapping.status === 'active'" size="sm" variant="ghost" :aria-label="`Forget ${item.code}`" @click="setCode(item.code, null)">Forget</Button>
            </li>
        </ul>
        <p v-else-if="codes" class="mb-4 text-sm">No codes yet.</p>
        <form v-if="mayMap && mapping.status === 'active'" class="grid max-w-lg gap-3" aria-label="Set a code" @submit.prevent="setCode(link.code, link.medicine!.id)">
            <FormField v-model="link.code" label="The hospital’s code" maxlength="100" required />
            <p v-if="link.medicine" class="flex items-center gap-2 rounded-md border p-3 text-sm">
                <span class="grow">{{ link.medicine.name }}</span>
                <Button type="button" size="sm" variant="ghost" @click="link.medicine = undefined">Change medicine</Button>
            </p>
            <MedicinePicker v-else label="Medicine" @select="(medicine) => (link.medicine = medicine)" />
            <Button type="submit" class="justify-self-start" :disabled="!link.medicine || map.busy.value">Set code</Button>
        </form>
    </section>

    <ModalForm
        v-model:open="open"
        :title="titles[form]()[0]"
        :description="titles[form]()[1]"
        :submit-label="titles[form]()[2]"
        :error="save.error.value"
        :busy="save.busy.value"
        @submit="submit"
    >
        <FormField v-if="form === 'connect'" v-model="name" label="Hospital" maxlength="255" required />
    </ModalForm>
</template>

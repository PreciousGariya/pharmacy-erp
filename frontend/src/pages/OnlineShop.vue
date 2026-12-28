<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import MedicinePicker from '@/components/MedicinePicker.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { optional } from '@/lib/format';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

interface Shop {
    shop: { slug: string; open: boolean; hold_hours: number; notice: string | null } | null;
    medicines: { id: number; name: string; sku: string; problem: string | null }[];
    in_plan: boolean;
}

const session = useSession();
const mayManage = session.here('branches.manage');
const mayPublish = session.here('medicines.update');
const { busy, error, run } = useRequest();
const save = useRequest();
const publishing = useRequest();
const { fields } = save;
const data = ref<Shop>();
const notice = ref('');
const form = reactive({ slug: '', open: false, hold_hours: 24 as string | number, notice: '' });
const load = () =>
    run(async () => {
        data.value = (await api<{ data: Shop }>('GET', '/online-shop')).data;
    });
onMounted(async () => {
    if ((await load()) && data.value?.shop) {
        Object.assign(form, data.value.shop, { notice: data.value.shop.notice ?? '' });
    }
});

async function submit() {
    notice.value = '';
    const body = { ...form, hold_hours: Number(form.hold_hours), notice: optional(form.notice) };
    if (await save.run(() => api('PUT', '/online-shop', body))) {
        notice.value = 'Saved.';
        await load();
    }
}

async function publish(id: number, published: boolean) {
    if (await publishing.run(() => api('PUT', `/online-shop/medicines/${id}`, { published }))) {
        await load();
    }
}
</script>

<template>
    <PageHeader title="Online shop" description="Customers ask for goods and collect them here. It takes no payment and delivers nothing.">
        <Button v-if="data?.shop?.open" variant="outline" as-child>
            <RouterLink :to="`/shop/${data.shop.slug}`" target="_blank">See the shop<span class="sr-only"> in a new tab</span></RouterLink>
        </Button>
    </PageHeader>
    <ErrorNote :message="error" class="mb-4" />
    <template v-if="data">
        <p v-if="!data.in_plan" class="mb-4 max-w-xl rounded-md border bg-card p-3 text-sm">Your plan has no online shop, so it’s closed.</p>
        <form v-if="mayManage" class="mb-8 grid max-w-xl gap-4 rounded-lg border bg-card p-4" aria-label="Shop settings" @submit.prevent="submit">
            <ErrorNote :message="save.error.value" />
            <FormField
                v-model="form.slug"
                label="Address"
                maxlength="63"
                pattern="[a-z0-9\-]{3,63}"
                required
                hint="Lowercase letters, digits and hyphens. It comes after /shop/."
                :errors="fields.slug"
            />
            <FormField v-model="form.hold_hours" label="Hours an order waits" type="number" min="1" max="168" required hint="First for your answer, then to be collected." />
            <FormField v-model="form.notice" label="Notice to customers" maxlength="500" />
            <SelectField
                v-model="form.open"
                label="The shop is"
                :options="[
                    { value: false, label: 'Closed' },
                    { value: true, label: 'Open to everyone' },
                ]"
            />
            <div class="flex items-center gap-3">
                <Button type="submit" :disabled="save.busy.value">Save</Button>
                <p role="status" class="text-sm">{{ notice }}</p>
            </div>
        </form>
        <section aria-labelledby="offered-title" class="grid max-w-xl gap-3">
            <h2 id="offered-title" class="text-lg font-semibold">Medicines it offers</h2>
            <ErrorNote :message="publishing.error.value" />
            <MedicinePicker v-if="mayPublish" label="Offer a medicine" @select="(medicine) => publish(medicine.id, true)" />
            <ListState :items="data.medicines" :busy error="" :next="undefined" empty="Nothing is offered yet.">
                <ul class="divide-y text-sm">
                    <li v-for="medicine in data.medicines" :key="medicine.id" class="flex items-center gap-3 p-3">
                        <span class="grow">
                            <strong class="font-medium">{{ medicine.name }}</strong> {{ medicine.sku }}
                            <span v-if="medicine.problem" class="block text-destructive">Not shown. {{ medicine.problem }}</span>
                        </span>
                        <Button v-if="mayPublish" size="sm" variant="ghost" :aria-label="`Stop offering ${medicine.name}`" @click="publish(medicine.id, false)">Remove</Button>
                    </li>
                </ul>
            </ListState>
        </section>
    </template>
</template>

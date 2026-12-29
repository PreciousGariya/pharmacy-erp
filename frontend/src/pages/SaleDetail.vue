<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import { useRoute } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SalePaper from '@/components/SalePaper.vue';
import SelectField from '@/components/SelectField.vue';
import TenderFields from '@/components/TenderFields.vue';
import { Button } from '@/components/ui/button';
import { api, newKey } from '@/lib/api';
import { money, paise, rupeesOf, tenderOf, words } from '@/lib/format';
import { paperOptions, printPaper, usePaper } from '@/lib/paper';
import { useRequest } from '@/lib/request';
import type { Sale, TenderForm } from '@/lib/types';
import { useSession } from '@/stores/session';

const route = useRoute();
const session = useSession();
const { busy, error, run } = useRequest();
const sale = ref<Sale>();
const load = () =>
    run(async () => {
        sale.value = (await api<{ data: Sale }>('GET', `/sales/${route.params.id}`)).data;
    });
onMounted(load);

const paper = usePaper();
/** The return whose credit note is shown, or 0 for the sale itself. */
const shown = ref(0);
const documents = computed(() => [
    { value: 0, label: `Invoice ${sale.value?.number}` },
    ...(sale.value?.returns ?? []).map((item) => ({ value: item.id, label: `Credit note ${item.number}` })),
]);

const open = ref(false);
const giveBack = useRequest();
const form = reactive({ item_id: 0, quantity: '', bucket: 'quarantine' as 'quarantine' | 'damaged', reason: '' });
const returnable = computed(() => sale.value?.items.filter((item) => item.returned < item.quantity) ?? []);
let key = '';

function start() {
    key = newKey();
    giveBack.error.value = '';
    const item = returnable.value[0]!;
    Object.assign(form, { item_id: item.id, quantity: '', bucket: 'quarantine', reason: '' });
    open.value = true;
}

async function submit() {
    const body = {
        reason: form.reason,
        lines: [{ sale_item_id: form.item_id, quantity: Number(form.quantity), bucket: form.bucket }],
    };
    if (await giveBack.run(() => api('POST', `/sales/${sale.value!.id}/returns`, body, key))) {
        open.value = false;
        await load();
    }
}

const refunding = ref<Sale['returns'][number]>();
const refundOpen = ref(false);
const refund = useRequest();
const tender = ref<TenderForm>({ mode: 'cash', amount: '', reference: '' });
/** What a return may still give back, in paise: never more than was paid. */
const refundable = (item: Sale['returns'][number]) =>
    Math.max(0, Math.min(paise(item.total) - paise(item.refunded), Math.round(-Number(sale.value!.open) * 100)));

function startRefund(item: Sale['returns'][number]) {
    key = newKey();
    refund.error.value = '';
    refunding.value = item;
    tender.value = { mode: 'cash', amount: rupeesOf(refundable(item)), reference: '' };
    refundOpen.value = true;
}

async function submitRefund() {
    const path = `/sale-returns/${refunding.value!.id}/refunds`;
    if (await refund.run(() => api('POST', path, tenderOf(tender.value), key))) {
        refundOpen.value = false;
        await load();
    }
}

const print = () => printPaper(documents.value.find((item) => item.value === shown.value)!.label);
</script>

<template>
    <PageHeader :title="sale ? `Sale ${sale.number}` : 'Sale'">
        <Button v-if="sale" variant="outline" @click="print">Print</Button>
        <Button v-if="returnable.length && session.here('sales.return')" @click="start">Take goods back</Button>
    </PageHeader>
    <ErrorNote :message="error" />
    <p v-if="busy && !sale" role="status">Loading…</p>
    <template v-if="sale">
        <div class="mb-4 flex flex-wrap gap-4">
            <SelectField v-if="sale.returns.length" v-model="shown" label="Document" :options="documents" />
            <SelectField v-model="paper" label="Paper" :options="paperOptions" />
        </div>
        <SalePaper :sale="sale" :paper="paper" :return-id="shown" />
    </template>
    <template v-if="sale && session.here('payments.refund')">
        <template v-for="item in sale.returns" :key="item.id">
            <Button v-if="refundable(item)" class="mt-4" @click="startRefund(item)">
                Refund {{ money(rupeesOf(refundable(item))) }} for {{ item.number }}
            </Button>
        </template>
    </template>

    <ModalForm
        v-model:open="open"
        title="Take goods back"
        description="They can’t be sold again until someone has checked them."
        :error="giveBack.error.value"
        :busy="giveBack.busy.value"
        submit-label="Take back"
        @submit="submit"
    >
        <SelectField
            v-model="form.item_id"
            label="Goods"
            :options="returnable.map((item) => ({ value: item.id, label: `${item.medicine_name} ${item.batch_no}: ${item.quantity - item.returned} ${item.base_unit}` }))"
        />
        <FormField v-model="form.quantity" label="Quantity (base units)" type="number" min="1" required />
        <SelectField
            v-model="form.bucket"
            label="State"
            :options="(['quarantine', 'damaged'] as const).map((value) => ({ value, label: words(value) }))"
        />
        <FormField v-model="form.reason" label="Reason" maxlength="500" required />
    </ModalForm>

    <ModalForm
        v-model:open="refundOpen"
        :title="`Refund ${refunding?.number}`"
        description="Cash comes from your own open shift."
        :error="refund.error.value"
        :busy="refund.busy.value"
        submit-label="Refund"
        @submit="submitRefund"
    >
        <TenderFields v-model="tender" />
    </ModalForm>
</template>

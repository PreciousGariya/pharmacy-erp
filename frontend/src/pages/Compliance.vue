<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import ListState from '@/components/ListState.vue';
import ModalForm from '@/components/ModalForm.vue';
import PageHeader from '@/components/PageHeader.vue';
import SelectField from '@/components/SelectField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { formatDate, optional, words } from '@/lib/format';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

type Scheduled = 'schedule_h' | 'schedule_h1' | 'schedule_x';

interface Standing {
    live: boolean;
    signed: boolean;
    licensed: boolean;
    today: string;
    areas: string[];
    licences: {
        id: number;
        kind: string;
        number: string;
        authority: string | null;
        valid_from: string;
        valid_until: string | null;
        withdrawn_at: string | null;
        withdrawn_reason: string | null;
    }[];
    signoffs: {
        id: number;
        area: string;
        reference: string;
        jurisdiction: string;
        interpretation: string;
        effective_from: string;
        review_on: string;
        credential: string;
        signed_by: string;
        withdrawn_at: string | null;
    }[];
    policies: {
        id: number;
        classification: Scheduled;
        allowed: boolean;
        needs_registration: boolean;
        needs_address: boolean;
        needs_scan: boolean;
        wholesale: boolean;
        online: boolean;
        valid_days: number | null;
        reference: string;
        effective_from: string;
    }[];
}

/** The points of docs/COMPLIANCE.md that each area covers. */
const about: Record<string, string> = {
    licensing: 'Licences, pharmacists, prescriptions, registers and how long records are kept',
    classification: 'The class of each medicine, from verified data',
    tax: 'GST registration, rates, HSN codes, and what an invoice must show',
    pricing: 'MRP, schemes and loose sales',
    privacy: 'Patient rights, access, vendors, breaches and deletion',
    stock_safety: 'Cold chain, expiry, recall, disposal and returns',
    register: 'These sign-offs are complete, with tests and review dates',
};
const classes: Scheduled[] = ['schedule_h', 'schedule_h1', 'schedule_x'];

const session = useSession();
const signs = session.here('compliance.approve');
const { error, run } = useRequest();
const standing = ref<Standing>();
const load = () =>
    run(async () => {
        standing.value = (await api<{ data: Standing }>('GET', '/compliance')).data;
    });
onMounted(load);

const signoff = (area: string) => standing.value?.signoffs.find((item) => item.area === area && !item.withdrawn_at);
/** The newest rules of a class first. Those of a later day don’t apply yet. */
const rules = (name: Scheduled) => standing.value?.policies.filter((item) => item.classification === name) ?? [];
const summary = computed(() => {
    const now = standing.value;
    if (!now) return '';
    if (now.live) return 'Signed off and licensed: receipts are tax invoices.';
    if (now.signed) return 'No licence is in force, so this branch can’t sell.';
    return 'On trial: receipts say they aren’t tax invoices. Don’t sell to real customers.';
});

type Form = 'licence' | 'signoff' | 'policy' | 'withdraw';
const form = ref<Form>('licence');
const open = ref(false);
const save = useRequest();
const { fields } = save;
const blank = () => ({
    kind: '',
    number: '',
    authority: '',
    valid_from: '',
    valid_until: '',
    area: '',
    reference: '',
    jurisdiction: '',
    interpretation: '',
    effective_from: standing.value?.today ?? '',
    review_on: '',
    credential: '',
    classification: 'schedule_h' as Scheduled,
    allowed: true,
    needs_registration: false,
    needs_address: false,
    needs_scan: false,
    wholesale: false,
    online: false,
    valid_days: '' as string | number,
    reason: '',
    path: '',
});
const input = reactive(blank());

function start(next: Form, values: Partial<ReturnType<typeof blank>> = {}) {
    form.value = next;
    save.error.value = '';
    fields.value = {};
    Object.assign(input, blank(), values);
    open.value = true;
}

const titles = computed<Record<Form, [string, string]>>(() => ({
    licence: ['Add licence', 'Copy it from the paper. The software can’t check whether it is genuine.'],
    signoff: [`Sign off: ${words(input.area)}`, 'You sign in your own name, for this branch. Everyone can see what you based it on.'],
    policy: [`Rules for ${words(input.classification)}`, 'They replace the present rules from their date.'],
    withdraw: ['Withdraw', 'It stays on record with your reason.'],
}));

async function submit() {
    const { reference, effective_from } = input;
    const [path, body] = {
        licence: () => [
            '/compliance/licences',
            {
                kind: input.kind,
                number: input.number,
                authority: optional(input.authority),
                valid_from: input.valid_from,
                valid_until: optional(input.valid_until),
            },
        ],
        signoff: () => [
            '/compliance/signoffs',
            {
                area: input.area,
                reference,
                jurisdiction: input.jurisdiction,
                interpretation: input.interpretation,
                effective_from,
                review_on: input.review_on,
                credential: input.credential,
            },
        ],
        policy: () => [
            '/compliance/policies',
            {
                classification: input.classification,
                allowed: input.allowed,
                needs_registration: input.needs_registration,
                needs_address: input.needs_address,
                needs_scan: input.needs_scan,
                wholesale: input.allowed && input.wholesale,
                online: input.allowed && input.online,
                valid_days: input.valid_days ? Number(input.valid_days) : null,
                reference,
                effective_from,
            },
        ],
        withdraw: () => [input.path, { reason: input.reason }],
    }[form.value]() as [string, unknown];
    if (await save.run(() => api('POST', path, body))) {
        open.value = false;
        await load();
    }
}

const ended = (licence: Standing['licences'][number]) =>
    !!licence.withdrawn_at || (licence.valid_until !== null && licence.valid_until < standing.value!.today);
</script>

<template>
    <PageHeader title="Compliance" :description="summary" />
    <ErrorNote :message="error" class="mb-4" />
    <div v-if="standing" class="grid gap-8">
        <section aria-labelledby="licences-title">
            <div class="mb-3 flex items-center justify-between gap-2">
                <h2 id="licences-title" class="text-lg font-semibold">Licences</h2>
                <Button v-if="signs || session.here('branches.manage')" size="sm" variant="outline" @click="start('licence')">Add licence</Button>
            </div>
            <ListState :items="standing.licences" :busy="false" error="" :next="undefined" empty="No licence was recorded.">
                <ul class="divide-y text-sm">
                    <li v-for="licence in standing.licences" :key="licence.id" class="flex items-start gap-3 p-3">
                        <p class="grow">
                            <strong class="font-medium">{{ licence.kind }} {{ licence.number }}</strong>
                            <Badge v-if="ended(licence)" variant="secondary">{{ licence.withdrawn_at ? 'Withdrawn' : 'Ended' }}</Badge>
                            <span class="block text-muted-foreground">
                                {{ formatDate(licence.valid_from) }} to {{ licence.valid_until ? formatDate(licence.valid_until) : 'further notice'
                                }}{{ licence.authority ? `, ${licence.authority}` : '' }}{{ licence.withdrawn_reason ? `. ${licence.withdrawn_reason}` : '' }}
                            </span>
                        </p>
                        <Button
                            v-if="!licence.withdrawn_at && (signs || session.here('branches.manage'))"
                            size="sm"
                            variant="ghost"
                            :aria-label="`Withdraw licence ${licence.number}`"
                            @click="start('withdraw', { path: `/compliance/licences/${licence.id}/withdrawal` })"
                        >
                            Withdraw
                        </Button>
                    </li>
                </ul>
            </ListState>
        </section>

        <section aria-labelledby="signoffs-title">
            <h2 id="signoffs-title" class="text-lg font-semibold">Sign-offs</h2>
            <p class="mb-3 text-sm text-muted-foreground">
                A registered pharmacist, a tax professional and a legal owner check these before real use. The software knows none of the rules.
            </p>
            <ul class="divide-y rounded-lg border bg-card text-sm">
                <li v-for="area in standing.areas" :key="area" class="flex flex-wrap items-start gap-3 p-3">
                    <div class="grow basis-64">
                        <h3 class="font-medium">
                            {{ words(area) }}
                            <Badge :variant="signoff(area) ? 'secondary' : 'default'">{{ signoff(area) ? 'Signed' : 'Open' }}</Badge>
                        </h3>
                        <p class="text-muted-foreground">{{ about[area] }}</p>
                        <p v-if="signoff(area)" class="mt-1">
                            {{ signoff(area)!.interpretation }}
                            <span class="block text-muted-foreground">
                                {{ signoff(area)!.reference }}, {{ signoff(area)!.jurisdiction }}. {{ signoff(area)!.signed_by }}, {{ signoff(area)!.credential }}.
                                From {{ formatDate(signoff(area)!.effective_from) }}, check again on {{ formatDate(signoff(area)!.review_on) }}.
                            </span>
                        </p>
                    </div>
                    <template v-if="signs">
                        <Button size="sm" variant="outline" :aria-label="`${signoff(area) ? 'Sign again' : 'Sign off'} ${words(area)}`" @click="start('signoff', { area })">
                            {{ signoff(area) ? 'Sign again' : 'Sign off' }}
                        </Button>
                        <Button
                            v-if="signoff(area)"
                            size="sm"
                            variant="ghost"
                            :aria-label="`Withdraw ${words(area)}`"
                            @click="start('withdraw', { path: `/compliance/signoffs/${signoff(area)!.id}/withdrawal` })"
                        >
                            Withdraw
                        </Button>
                    </template>
                </li>
            </ul>
        </section>

        <section aria-labelledby="rules-title">
            <h2 id="rules-title" class="mb-3 text-lg font-semibold">Rules for scheduled medicines</h2>
            <ul class="divide-y rounded-lg border bg-card text-sm">
                <li v-for="name in classes" :key="name" class="flex flex-wrap items-start gap-3 p-3">
                    <div class="grow basis-64">
                        <h3 class="font-medium">{{ words(name) }}</h3>
                        <p v-if="!rules(name).length" class="text-muted-foreground">No rules yet. Once signed off, the branch can’t sell this class without them.</p>
                        <p v-for="rule in rules(name).slice(0, 3)" :key="rule.id">
                            From {{ formatDate(rule.effective_from) }}:
                            {{
                                rule.allowed
                                    ? [
                                          'a verified prescription',
                                          rule.needs_registration && 'the prescriber’s registration',
                                          rule.needs_address && 'the patient’s address',
                                          rule.needs_scan && 'a scan',
                                          rule.valid_days && `at most ${rule.valid_days} days old`,
                                      ]
                                          .filter(Boolean)
                                          .join(', ') + (rule.wholesale ? '; wholesale to licensed buyers without one' : '') + (rule.online ? '; offered online' : '')
                                    : 'not sold here'
                            }}
                            <span class="text-muted-foreground">({{ rule.reference }})</span>
                        </p>
                    </div>
                    <Button v-if="signs" size="sm" variant="outline" :aria-label="`Set rules for ${words(name)}`" @click="start('policy', { classification: name })">Set rules</Button>
                </li>
            </ul>
        </section>
    </div>

    <ModalForm
        v-model:open="open"
        :title="titles[form][0]"
        :description="titles[form][1]"
        :error="save.error.value"
        :busy="save.busy.value"
        :submit-label="form === 'signoff' ? 'Sign' : form === 'withdraw' ? 'Withdraw' : 'Save'"
        @submit="submit"
    >
        <template v-if="form === 'licence'">
            <FormField v-model="input.kind" label="Kind of licence" maxlength="100" required />
            <FormField v-model="input.number" label="Number" maxlength="100" required />
            <FormField v-model="input.authority" label="Issued by" maxlength="255" />
            <div class="grid gap-4 sm:grid-cols-2">
                <FormField v-model="input.valid_from" label="Valid from" type="date" required />
                <FormField v-model="input.valid_until" label="Valid until" type="date" :errors="fields.valid_until" hint="Empty when it has no end." />
            </div>
        </template>
        <template v-else-if="form === 'signoff'">
            <FormField v-model="input.reference" label="Official source and version" maxlength="500" required />
            <FormField v-model="input.jurisdiction" label="Where it applies" maxlength="100" required />
            <FormField v-model="input.interpretation" label="What it means for this branch" maxlength="2000" required />
            <div class="grid gap-4 sm:grid-cols-2">
                <FormField v-model="input.effective_from" label="In effect from" type="date" required />
                <FormField v-model="input.review_on" label="Check again on" type="date" required :errors="fields.review_on" />
            </div>
            <FormField v-model="input.credential" label="Your qualification and registration" maxlength="255" required />
        </template>
        <template v-else-if="form === 'policy'">
            <SelectField
                v-model="input.allowed"
                label="This class"
                :options="[
                    { value: true, label: 'Is sold on a verified prescription' },
                    { value: false, label: 'Isn’t sold here' },
                ]"
            />
            <fieldset v-if="input.allowed" class="grid gap-2 text-sm">
                <legend class="mb-1 font-medium">The prescription also needs</legend>
                <label class="flex items-center gap-2"><input v-model="input.needs_registration" type="checkbox" class="accent-primary" /> The prescriber’s registration number</label>
                <label class="flex items-center gap-2"><input v-model="input.needs_address" type="checkbox" class="accent-primary" /> The patient’s address</label>
                <label class="flex items-center gap-2"><input v-model="input.needs_scan" type="checkbox" class="accent-primary" /> A scan</label>
            </fieldset>
            <label v-if="input.allowed" class="flex items-center gap-2 text-sm">
                <input v-model="input.wholesale" type="checkbox" class="accent-primary" /> May go wholesale to a licensed buyer without a prescription
            </label>
            <label v-if="input.allowed" class="flex items-center gap-2 text-sm">
                <input v-model="input.online" type="checkbox" class="accent-primary" /> May be offered online; the customer brings the prescription
            </label>
            <FormField v-if="input.allowed" v-model="input.valid_days" label="Valid for (days)" type="number" min="1" max="3650" hint="Empty for no limit." />
            <FormField v-model="input.reference" label="Official source and version" maxlength="500" required />
            <FormField v-model="input.effective_from" label="In effect from" type="date" :min="standing?.today" required :errors="fields.effective_from" />
        </template>
        <FormField v-else v-model="input.reason" label="Reason" maxlength="500" required />
    </ModalForm>
</template>

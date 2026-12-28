<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import { ApiError, api } from '@/lib/api';
import { useRequest } from '@/lib/request';
import { useSession } from '@/stores/session';

interface TwoFactor {
    enabled: boolean;
    setup: { qr_code_svg: string; key: string } | null;
    recovery_codes: string[] | null;
}

const session = useSession();
const { busy, error, run } = useRequest();
const state = ref<TwoFactor>();
const locked = ref(false);
const password = ref('');
const code = ref('');
const showCodes = ref(false);

const qrCode = computed(() => `data:image/svg+xml,${encodeURIComponent(state.value?.setup?.qr_code_svg ?? '')}`);

/** Makes a change, if any, then shows the result. Asks for the password when the server wants it. */
const act = (work?: () => Promise<unknown>) =>
    run(async () => {
        try {
            await work?.();
            state.value = await api<TwoFactor>('GET', '/me/two-factor');
            locked.value = false;
        } catch (caught) {
            if (!(caught instanceof ApiError && caught.status === 423)) {
                throw caught;
            }
            locked.value = true;
        }
    });
onMounted(() => act());

async function unlock() {
    await act(() => api('POST', '/auth/confirm-password', { password: password.value }));
    password.value = '';
}

const start = () => act(() => api('POST', '/me/two-factor'));

async function confirm() {
    const confirmed = await act(() => api('POST', '/me/two-factor/confirm', { code: code.value }));
    code.value = '';
    if (confirmed && state.value?.enabled) {
        showCodes.value = true;
        await session.load();
    }
}

async function replaceCodes() {
    if (await act(() => api('POST', '/me/two-factor/recovery-codes'))) {
        showCodes.value = true;
    }
}

async function turnOff() {
    if (window.confirm('Turn off two-factor sign-in? Your password alone will be enough to sign in.')) {
        await act(() => api('DELETE', '/me/two-factor'));
        showCodes.value = false;
        await session.load();
    }
}
</script>

<template>
    <PageHeader title="Security" description="A code from your phone, as well as your password, to sign in." />
    <div class="grid max-w-lg gap-4 rounded-lg border bg-card p-5">
        <ErrorNote :message="error" />
        <p v-if="!state && !locked && busy" role="status">Loading…</p>

        <form v-if="locked" class="grid gap-4" @submit.prevent="unlock">
            <FormField
                v-model="password"
                label="Your password"
                type="password"
                autocomplete="current-password"
                hint="Enter it again to see or change these settings."
                required
            />
            <Button type="submit" class="justify-self-start" :disabled="busy">Continue</Button>
        </form>

        <template v-else-if="state?.enabled">
            <p><strong>Two-factor sign-in is on.</strong> {{ state.recovery_codes?.length }} recovery codes left.</p>
            <template v-if="showCodes">
                <p class="text-sm">
                    Keep these somewhere safe, away from your phone. Each one signs you in once if you lose it.
                </p>
                <ul class="grid grid-cols-2 gap-1 font-mono text-sm" aria-label="Recovery codes">
                    <li v-for="item in state.recovery_codes" :key="item">{{ item }}</li>
                </ul>
            </template>
            <div class="flex flex-wrap gap-2">
                <Button v-if="!showCodes" variant="outline" @click="showCodes = true">Show recovery codes</Button>
                <Button variant="outline" :disabled="busy" @click="replaceCodes">Replace recovery codes</Button>
                <Button variant="outline" :disabled="busy" @click="turnOff">Turn off</Button>
            </div>
        </template>

        <form v-else-if="state?.setup" class="grid gap-4" @submit.prevent="confirm">
            <p class="text-sm">Scan this with an authenticator app, then enter the code it shows.</p>
            <img :src="qrCode" alt="QR code for your authenticator app" class="size-48 bg-white" />
            <p class="text-sm">
                Can’t scan it? Enter this key: <code class="break-all">{{ state.setup.key }}</code>
            </p>
            <FormField v-model="code" label="Code" inputmode="numeric" autocomplete="one-time-code" required />
            <Button type="submit" class="justify-self-start" :disabled="busy">Turn on</Button>
        </form>

        <template v-else-if="state">
            <p>Two-factor sign-in is off.</p>
            <Button class="justify-self-start" :disabled="busy" @click="start">Set it up</Button>
        </template>
    </div>
</template>

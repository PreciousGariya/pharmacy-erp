<script setup lang="ts">
import { ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestCard from '@/layouts/GuestCard.vue';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';

const route = useRoute();
const router = useRouter();
const { busy, error, fields, run } = useRequest();
const email = ref(String(route.query.email ?? ''));
const password = ref('');
const confirmation = ref('');

async function submit() {
    const done = await run(() =>
        api('POST', '/auth/reset-password', {
            token: route.params.token,
            email: email.value,
            password: password.value,
            password_confirmation: confirmation.value,
        }),
    );
    if (done) {
        await router.replace({ path: '/sign-in', query: { reset: '1' } });
    }
}
</script>

<template>
    <GuestCard title="Set your password">
        <form class="grid gap-4" @submit.prevent="submit">
            <ErrorNote :message="error" />
            <FormField v-model="email" label="Email" type="email" autocomplete="username" readonly />
            <FormField
                v-model="password"
                label="New password"
                type="password"
                autocomplete="new-password"
                minlength="12"
                hint="At least 12 characters."
                required
                autofocus
                :errors="fields.password"
            />
            <FormField
                v-model="confirmation"
                label="Repeat new password"
                type="password"
                autocomplete="new-password"
                required
            />
            <Button type="submit" :disabled="busy">Set password</Button>
        </form>
    </GuestCard>
</template>

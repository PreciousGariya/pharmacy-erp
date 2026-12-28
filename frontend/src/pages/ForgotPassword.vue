<script setup lang="ts">
import { ref } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestCard from '@/layouts/GuestCard.vue';
import { api } from '@/lib/api';
import { useRequest } from '@/lib/request';

const { busy, error, fields, run } = useRequest();
const email = ref('');
const sent = ref(false);

async function submit() {
    sent.value = await run(() => api('POST', '/auth/forgot-password', { email: email.value }));
}
</script>

<template>
    <GuestCard title="Forgot password">
        <p v-if="sent" role="status" class="text-sm">
            If {{ email }} has an account, we sent it a link to set a new password. The link works for 60 minutes.
        </p>
        <form v-else class="grid gap-4" @submit.prevent="submit">
            <ErrorNote :message="error" />
            <FormField
                v-model="email"
                label="Email"
                type="email"
                autocomplete="username"
                required
                autofocus
                :errors="fields.email"
            />
            <Button type="submit" :disabled="busy">Send link</Button>
        </form>
        <RouterLink to="/sign-in" class="mt-4 inline-block text-sm text-primary underline underline-offset-4">
            Back to sign in
        </RouterLink>
    </GuestCard>
</template>

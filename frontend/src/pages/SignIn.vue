<script setup lang="ts">
import { ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import ErrorNote from '@/components/ErrorNote.vue';
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestCard from '@/layouts/GuestCard.vue';
import { useRequest } from '@/lib/request';
import { nextPath } from '@/router';
import { useSession } from '@/stores/session';

const route = useRoute();
const router = useRouter();
const session = useSession();
const { busy, error, run } = useRequest();
const email = ref('');
const password = ref('');

async function submit() {
    let needsCode = false;
    const accepted = await run(async () => {
        needsCode = await session.signIn(email.value, password.value);
    });
    if (!accepted) {
        password.value = '';
    } else if (needsCode) {
        await router.push({ path: '/two-factor-challenge', query: route.query });
    } else {
        await router.replace(nextPath(route.query.next));
    }
}
</script>

<template>
    <GuestCard title="Sign in">
        <form class="grid gap-4" @submit.prevent="submit">
            <p v-if="route.query.reset" role="status" class="text-sm">Your password is set. Sign in with it.</p>
            <ErrorNote :message="error" />
            <FormField v-model="email" label="Email" type="email" autocomplete="username" required autofocus />
            <FormField
                v-model="password"
                label="Password"
                type="password"
                autocomplete="current-password"
                required
            />
            <Button type="submit" :disabled="busy">{{ busy ? 'Signing in…' : 'Sign in' }}</Button>
            <RouterLink to="/forgot-password" class="text-sm text-primary underline underline-offset-4">
                Forgot password?
            </RouterLink>
        </form>
    </GuestCard>
</template>

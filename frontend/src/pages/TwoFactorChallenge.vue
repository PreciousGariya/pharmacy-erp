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
const code = ref('');

async function submit() {
    if (await run(() => session.answerChallenge(code.value))) {
        await router.replace(nextPath(route.query.next));
    } else {
        code.value = '';
    }
}
</script>

<template>
    <GuestCard title="Enter your code">
        <form class="grid gap-4" @submit.prevent="submit">
            <ErrorNote :message="error" />
            <FormField
                v-model="code"
                label="Code"
                autocomplete="one-time-code"
                hint="The 6 digits in your authenticator app, or a recovery code."
                required
                autofocus
            />
            <Button type="submit" :disabled="busy">Continue</Button>
            <RouterLink to="/sign-in" class="text-sm text-primary underline underline-offset-4">Start over</RouterLink>
        </form>
    </GuestCard>
</template>

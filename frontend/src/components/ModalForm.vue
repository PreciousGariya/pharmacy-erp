<script setup lang="ts">
import { ref, watch } from 'vue';
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { notify } from '@/lib/toast';

const props = defineProps<{
    title: string;
    description: string;
    error: string;
    busy: boolean;
    submitLabel?: string;
    wide?: boolean;
}>();
const emit = defineEmits<{ submit: [] }>();
const open = defineModel<boolean>('open', { required: true });
const sent = ref(false);

function submit() {
    sent.value = true;
    emit('submit');
}

// A form that closes by itself after sending has done its work. Without a word people wonder...
watch(open, (isOpen) => {
    if (!isOpen && sent.value && !props.busy && !props.error) {
        notify(`${props.title}: done`);
    }
    sent.value = false;
});
watch(
    () => props.error,
    (message) => message && (sent.value = false),
);
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[92vh] overflow-y-auto" :class="wide ? 'sm:max-w-3xl' : ''">
            <form class="grid min-w-0 gap-4" @submit.prevent="submit">
                <DialogHeader>
                    <DialogTitle>{{ title }}</DialogTitle>
                    <DialogDescription>{{ description }}</DialogDescription>
                </DialogHeader>
                <ErrorNote :message="error" />
                <slot />
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Cancel</Button>
                    <Button type="submit" :disabled="busy">{{ submitLabel ?? 'Save' }}</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>

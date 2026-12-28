<script setup lang="ts">
import { computed } from 'vue';
import { Badge } from '@/components/ui/badge';
import { words } from '@/lib/format';

/** One colour per meaning on every page: green is done, amber waits for someone, red needs care, grey is over. */
const props = defineProps<{ status: string }>();

const tones = {
    success: ['active', 'approved', 'posted', 'verified', 'issued', 'collected', 'accepted', 'signed', 'captured', 'ready'],
    warning: ['submitted', 'recorded', 'placed', 'requested', 'draft', 'pending', 'open', 'dispatched', 'blocked'],
    danger: ['rejected', 'recalled', 'expired', 'suspended', 'failed', 'unclassified', 'revoked'],
};
const variant = computed(
    () => (Object.keys(tones) as (keyof typeof tones)[]).find((tone) => tones[tone].includes(props.status)) ?? 'secondary',
);
</script>

<template>
    <Badge :variant="variant">{{ words(status) }}</Badge>
</template>

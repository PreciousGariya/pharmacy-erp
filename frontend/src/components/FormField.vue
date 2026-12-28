<script setup lang="ts">
import { useId } from 'vue';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

defineOptions({ inheritAttrs: false });
defineProps<{ label: string; errors?: string[]; hint?: string }>();
const model = defineModel<string | number>({ required: true });
const id = useId();
</script>

<template>
    <div class="grid content-start gap-1.5" :class="$attrs.class">
        <Label :for="id">{{ label }}</Label>
        <Input
            :id="id"
            v-model="model"
            v-bind="{ ...$attrs, class: undefined }"
            :aria-invalid="!!errors"
            :aria-describedby="errors || hint ? `${id}-note` : undefined"
        />
        <p v-if="errors" :id="`${id}-note`" class="text-sm text-destructive">{{ errors[0] }}</p>
        <p v-else-if="hint" :id="`${id}-note`" class="text-sm text-muted-foreground">{{ hint }}</p>
    </div>
</template>

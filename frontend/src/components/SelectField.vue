<script setup lang="ts" generic="T extends string | number | boolean | null">
import { useId } from 'vue';
import { Label } from '@/components/ui/label';

defineOptions({ inheritAttrs: false });
defineProps<{ label: string; options: { value: T; label: string }[]; errors?: string[] }>();
const model = defineModel<T>({ required: true });
const id = useId();
</script>

<template>
    <div class="grid content-start gap-1.5" :class="$attrs.class">
        <Label :for="id">{{ label }}</Label>
        <select
            :id="id"
            v-model="model"
            v-bind="{ ...$attrs, class: undefined }"
            class="select"
            :aria-invalid="!!errors"
            :aria-describedby="errors ? `${id}-note` : undefined"
        >
            <option v-for="option in options" :key="String(option.value)" :value="option.value">
                {{ option.label }}
            </option>
        </select>
        <p v-if="errors" :id="`${id}-note`" class="text-sm text-destructive">{{ errors[0] }}</p>
    </div>
</template>

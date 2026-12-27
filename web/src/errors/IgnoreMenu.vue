<script setup lang="ts">
import { BellOffIcon, ChevronDownIcon } from '@lucide/vue';
import {
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuPortal,
  DropdownMenuRoot,
  DropdownMenuTrigger,
} from 'reka-ui';
import { ignoreOptions, type StatusChange } from './triage';

defineProps<{ disabled: boolean }>();
const emit = defineEmits<{ change: [change: StatusChange] }>();
</script>

<template>
  <DropdownMenuRoot :modal="false">
    <DropdownMenuTrigger as-child>
      <button class="btn" type="button" :disabled="disabled">
        <BellOffIcon :size="14" aria-hidden="true" />Ignore<ChevronDownIcon :size="14" aria-hidden="true" />
      </button>
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DropdownMenuContent class="menu" align="end" :side-offset="5" :collision-padding="8">
        <DropdownMenuItem
          v-for="option in ignoreOptions"
          :key="option.key"
          class="menu-item"
          @select="emit('change', { status: 'ignored', ...option.limits })"
        >
          {{ option.label }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>

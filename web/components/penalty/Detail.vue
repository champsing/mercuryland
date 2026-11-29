<!-- components/Detail.vue -->
<script setup lang="ts">
import {
    formatDetailHtml,
    stateColor,
    stateString,
    type PenItem,
} from "@/composables/penalty";
import { computed, ref, watch } from "vue";
import { VaChip, VaModal } from "vuestic-ui";
import Timeline from "./Timeline.vue";

const props = defineProps<{
    modelValue: PenItem | null;
}>();

const emit = defineEmits<{
    (e: "update:modelValue", value: PenItem | null): void;
}>();

// The list row already carries detail/history, so the modal renders without a
// request. Keep the last row around so closing does not collapse the dialog
// while its leave transition is still running.
const lastPenalty = ref<PenItem | null>(props.modelValue);
watch(
    () => props.modelValue,
    (value) => {
        if (value) lastPenalty.value = value;
    },
);

const shown = computed(() => props.modelValue ?? lastPenalty.value);
const renderedDetail = computed(() => formatDetailHtml(shown.value?.detail));
</script>

<template>
    <VaModal
        aria-label="懲罰詳情"
        :model-value="props.modelValue !== null"
        @update:model-value="emit('update:modelValue', null)"
        hide-default-actions
        size="small"
        close-button
        :mobile-fullscreen="false"
    >
        <div
            v-if="shown"
            class="max-h-[60vh] flex flex-col text-slate-800 dark:text-slate-100"
        >
            <!-- Header Section: Date & Chip (Column Flex) -->
            <div
                class="flex flex-col gap-1 pb-2 border-b border-black/5 dark:border-white/5"
            >
                <VaChip
                    readonly
                    outline
                    size="small"
                    :color="stateColor(shown.state, 'raw')"
                    class="w-fit shadow-sm"
                >
                    ● {{ stateString(shown.state) }}
                </VaChip>
                <div
                    class="text-xl font-medium tracking-wide text-zinc-200 dark:text-zinc-300"
                >
                    {{ shown.date }}
                </div>
            </div>

            <!-- Hero Section: Penalty Name (Shrinked size) -->
            <div
                class="py-2 my-1 max-h-[20vh] overflow-y-auto custom-scrollbar"
            >
                <div
                    class="text-xl md:text-2xl font-extrabold tracking-tight leading-tight text-transparent bg-clip-text bg-gradient-to-r from-sky-500 via-blue-600 to-indigo-600 dark:from-cyan-300 dark:via-sky-400 dark:to-indigo-400 drop-shadow-sm select-text"
                >
                    {{ shown.name }}
                </div>
            </div>

            <!-- Progress Section: Timeline wrapped in a subtle card -->
            <div
                v-if="shown.history.length"
                class="mb-4 p-4 rounded-2xl bg-white/10 dark:bg-slate-900/40 border border-white/20 dark:border-slate-800/30 shadow-inner"
            >
                <Timeline :history="shown.history" />
            </div>

            <!-- Detail Scroll Section with custom scrollbar & styled glass border -->
            <div
                class="mt-2 flex-1 flex flex-col overflow-y-auto custom-scrollbar"
            >
                <div
                    class="max-h-60 pr-2 rounded-2xl bg-white/20 dark:bg-slate-950/40 border border-white/30 dark:border-slate-900/50 p-4 shadow-sm"
                >
                    <div
                        v-if="renderedDetail"
                        class="penalty-detail text-sm md:text-base leading-relaxed text-slate-700 dark:text-slate-200"
                        v-html="renderedDetail"
                    ></div>
                    <p v-else class="text-sm text-zinc-500">尚無詳細內容</p>
                </div>
            </div>
        </div>
    </VaModal>
</template>

<style scoped>
/* Sizing override — appearance (glassomorphism) comes from
   styles/va-modal-glass.css */
:deep(.va-modal__dialog) {
    max-width: 520px !important;
    width: 95% !important;
}

/* v-html content is not touched by scoped styles, so target its images
   through the wrapper. */
.penalty-detail :deep(img) {
    max-width: 100%;
    height: auto;
    border-radius: 0.75rem;
}

/* Custom Scrollbar */
.custom-scrollbar::-webkit-scrollbar {
    width: 6px;
}
.custom-scrollbar::-webkit-scrollbar-track {
    background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
    @apply bg-slate-500/20 hover:bg-slate-500/40 dark:bg-slate-400/15 dark:hover:bg-slate-400/35 rounded-full;
}
</style>

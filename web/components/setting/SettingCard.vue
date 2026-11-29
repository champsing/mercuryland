<script setup lang="ts">
withDefaults(
    defineProps<{
        title: string;
        description?: string;
        /** `muted` renders a de-emphasised grey card for retired features. */
        tone?: "default" | "muted";
    }>(),
    { tone: "default" },
);
</script>

<template>
    <section
        class="flex flex-col rounded-3xl border p-6 shadow-[0_2px_16px_rgba(0,0,0,0.28),inset_0_1px_0_rgba(255,255,255,0.06)] backdrop-blur-md"
        :class="
            tone === 'muted'
                ? 'border-white/5 bg-zinc-900/40 opacity-70 grayscale'
                : 'border-white/10 bg-zinc-800/40'
        "
    >
        <header
            class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between sm:gap-4"
        >
            <div class="min-w-0">
                <h2 class="text-lg font-semibold text-neutral-100">
                    {{ title }}
                </h2>
                <p v-if="description" class="mt-1 text-sm text-zinc-400">
                    {{ description }}
                </p>
            </div>
            <div
                v-if="$slots.actions"
                class="flex shrink-0 flex-wrap items-center gap-2"
            >
                <slot name="actions" />
            </div>
        </header>
        <div class="mt-4 flex flex-1 flex-col">
            <slot />
        </div>
    </section>
</template>

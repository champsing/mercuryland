<script setup lang="ts">
import { useAuthState } from "@composables/authState";
import { VaIcon } from "vuestic-ui";

const authState = useAuthState();
</script>

<template>
    <section
        class="flex flex-col items-center justify-center gap-3 rounded-2xl border border-white/10 bg-white/5 p-6 text-center text-slate-100"
        aria-label="Discord 帳號"
    >
        <img
            v-if="authState.avatarUrl"
            :src="authState.avatarUrl"
            alt="Discord 頭像"
            class="h-24 w-24 rounded-full border-2 border-[#5bc6a1]/30 object-cover shadow-md shadow-black/20"
            referrerpolicy="no-referrer"
        />
        <div class="flex flex-wrap items-center justify-center gap-2">
            <h1 class="text-2xl font-bold">
                {{ authState.username || "Discord 使用者" }}
            </h1>
            <span
                v-if="authState.admin"
                class="inline-flex items-center gap-1 rounded-full border border-amber-300/30 bg-amber-300/10 px-2.5 py-0.5 text-xs font-medium text-amber-200"
            >
                <VaIcon name="shield" size="small" aria-hidden="true" />
                管理員
            </span>
        </div>
    </section>
</template>

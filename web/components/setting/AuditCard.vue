<script setup lang="ts">
import { RouterLink } from "vue-router";
import { VaIcon } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";
</script>

<template>
    <SettingCard
        title="稽核紀錄"
        description="檢視管理員操作與系統寫入紀錄，包含每次變更前後的內容。"
    >
        <RouterLink
            to="/settings/audit"
            class="inline-flex w-full items-center justify-center gap-2 rounded-full border border-white/10 bg-[#5bc6a1] px-4 py-2 text-sm font-semibold text-zinc-900 shadow-md shadow-black/20 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
        >
            <VaIcon name="fact_check" size="small" aria-hidden="true" />
            <span>開啟稽核紀錄</span>
        </RouterLink>
        <p class="mt-2 text-xs text-zinc-500">
            可依日期區間、分類、Actor 與 Action 篩選，並檢視單筆變更內容。
        </p>
    </SettingCard>
</template>

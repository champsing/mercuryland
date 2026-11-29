<script setup lang="ts">
import { ref } from "vue";
import api from "@composables/axios";
import { VaIcon } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";

const isVodDownloading = ref(false);

async function downloadDatabase() {
    if (isVodDownloading.value) return;

    try {
        isVodDownloading.value = true;
        const response = await api.get(`/api/setting/backup`, {
            responseType: "blob",
        });

        const blob = new Blob([response.data], {
            type: "application/octet-stream",
        });
        const url = window.URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = `backup-${new Date().toISOString().slice(0, 19).replace(/T/, "-")}.db`;
        document.body.appendChild(link);
        link.click();
        document.body.removeChild(link);
        window.URL.revokeObjectURL(url);
    } catch (error) {
        console.error("Database backup download failed", error);
    } finally {
        isVodDownloading.value = false;
    }
}
</script>

<template>
    <SettingCard
        title="資料備份"
        description="下載目前的 SQLite 資料庫快照，用於異地備援與還原。"
    >
        <button
            type="button"
            class="inline-flex w-full items-center justify-center gap-2 rounded-full border border-white/10 bg-[#5bc6a1] px-4 py-2 text-sm font-semibold text-zinc-900 shadow-md shadow-black/20 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
            :disabled="isVodDownloading"
            :aria-busy="isVodDownloading"
            @click="downloadDatabase"
        >
            <VaIcon
                :name="isVodDownloading ? 'autorenew' : 'download'"
                size="small"
                :class="isVodDownloading ? 'animate-spin' : ''"
                aria-hidden="true"
            />
            <span>{{ isVodDownloading ? "下載中…" : "下載資料庫" }}</span>
        </button>
        <p class="mt-2 text-xs text-zinc-500">
            檔案格式為 SQLite（.db），下載前請先確認已登入管理員帳號。
        </p>
    </SettingCard>
</template>

<script setup lang="ts">
import { onMounted, ref } from "vue";
import api from "@composables/axios";
import { VaIcon } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";

const authorizing = ref(false);
const errorMessage = ref("");
const authorizedAt = ref<string | null>(null);

async function fetchListenerStatus() {
    try {
        const { data } = await api.get<{ authorized_at: string | null }>(
            "/v1/auth/google/listener/status",
        );
        authorizedAt.value = data?.authorized_at ?? null;
    } catch (error) {
        // 狀態查詢失敗不影響授權按鈕，安靜處理即可
        console.error("Failed to fetch listener authorization status", error);
    }
}

onMounted(fetchListenerStatus);

// 把 RFC 3339 時間戳轉成本地時間的 YYYY-MM-DD HH:mm
function formatAuthorizedAt(value: string): string {
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) {
        return value;
    }
    const parts = new Intl.DateTimeFormat("zh-TW", {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        hourCycle: "h23",
    }).formatToParts(date);
    const pick = (type: string) =>
        parts.find((part) => part.type === type)?.value ?? "";
    return `${pick("year")}-${pick("month")}-${pick("day")} ${pick("hour")}:${pick("minute")}`;
}

async function startListenerAuthorization() {
    errorMessage.value = "";
    authorizing.value = true;
    try {
        const { data } = await api.post<{ url: string }>(
            "/v1/auth/google/listener/start",
        );
        if (!data?.url) {
            throw new Error("response missing url");
        }
        // 前往 Google 授權頁；完成後會導回 /link/result 並由監聽器自動啟用新權杖
        window.location.href = data.url;
    } catch (error) {
        authorizing.value = false;
        errorMessage.value =
            "無法開始授權，請確認網路狀態後再試；若問題持續請聯絡管理員。";
        console.error("Failed to start listener authorization", error);
    }
}
</script>

<template>
    <SettingCard
        title="YouTube 監聽器授權"
        description="按下按鈕後會前往 Google 授權頁，完成授權後監聽器會自動使用新的權杖讀取直播聊天室。"
    >
        <button
            type="button"
            class="inline-flex w-full items-center justify-center gap-2 rounded-full border border-white/10 bg-[#5bc6a1] px-4 py-2 text-sm font-semibold text-zinc-900 shadow-md shadow-black/20 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
            :disabled="authorizing"
            @click="startListenerAuthorization"
        >
            <VaIcon name="vpn_key" size="small" aria-hidden="true" />
            <span>{{
                authorizing
                    ? "正在前往授權頁…"
                    : authorizedAt
                      ? "重新授權 YouTube 監聽器"
                      : "授權 YouTube 監聽器"
            }}</span>
        </button>
        <p
            v-if="authorizedAt"
            class="mt-2 text-sm leading-relaxed text-zinc-400"
        >
            上次授權：{{ formatAuthorizedAt(authorizedAt) }}
        </p>
        <p
            v-if="errorMessage"
            class="mt-2 text-sm leading-relaxed text-rose-300"
            role="alert"
        >
            {{ errorMessage }}
        </p>
    </SettingCard>
</template>

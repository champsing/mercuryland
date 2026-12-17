<script setup lang="ts">
import { ref } from "vue";
import api from "@composables/axios";
import { VaIcon } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";

const authorizing = ref(false);
const errorMessage = ref("");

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
                authorizing ? "正在前往授權頁…" : "授權 YouTube 監聽器"
            }}</span>
        </button>
        <p
            v-if="errorMessage"
            class="mt-2 text-sm leading-relaxed text-rose-300"
            role="alert"
        >
            {{ errorMessage }}
        </p>
    </SettingCard>
</template>

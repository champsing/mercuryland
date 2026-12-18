<script setup lang="ts">
import api from "@composables/axios";
import { useAuthState } from "@composables/authState";
import { computed, ref } from "vue";
import { VaButton } from "vuestic-ui";

document.title = "連結 YouTube 頻道 - 水星人的夢幻樂園";

const authState = useAuthState();
const errorMessage = ref("");
const starting = ref<"discord" | "google" | null>(null);

// The youtube claim is read at login time, so the page steers users toward
// the provider that matches the binding the backend saw last.
const linked = computed(() => authState.youtube !== null);
const primaryProvider = computed<"discord" | "google">(() =>
    authState.youtube ? "discord" : "google",
);
const secondaryProvider = computed<"discord" | "google">(() =>
    authState.youtube ? "google" : "discord",
);

/**
 * Ask the backend for the provider's authorize URL (the backend binds it to a
 * one-time link intent tied to our Discord login) and follow it.
 */
async function startLink(provider: "discord" | "google") {
    if (starting.value) return;
    starting.value = provider;
    errorMessage.value = "";
    try {
        const response = await api.post("/v1/link/start", { provider });
        // The OAuth provider takes over from here; the backend redirects back
        // to /link/result once the flow finishes.
        window.location.href = response.data.url;
    } catch (error) {
        console.error("Failed to start the link flow:", error);
        errorMessage.value =
            "無法開始連結流程，請稍後再試；若問題持續請聯絡管理員。";
        starting.value = null;
    }
}
</script>

<template>
    <main class="flex min-h-[60vh] items-start justify-center px-4 py-10">
        <div
            class="w-full max-w-xl rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        >
            <h1 class="text-2xl font-bold">連結 YouTube 頻道</h1>
            <p class="mt-2 text-sm leading-relaxed text-slate-300">
                將您的 Discord 帳號連結至 YouTube
                頻道後，即可在直播聊天室留言累積水星幣，並使用
                <span class="font-mono">/coin</span> 指令查詢餘額。
            </p>

            <div
                v-if="!authState.isResolved"
                class="mt-6 text-sm text-zinc-400"
                role="status"
            >
                正在確認登入狀態…
            </div>
            <div
                v-else-if="!authState.isAuthenticated"
                class="mt-6 rounded-2xl border border-zinc-700/60 bg-zinc-900/50 p-6 text-center"
                role="status"
            >
                <h2 class="text-lg font-semibold text-zinc-200">請先登入</h2>
                <p class="mt-2 text-sm text-zinc-400">
                    連結功能需要登入後才能使用，請透過右上角或選單的「登入」完成
                    Discord 登入後再回到本頁。
                </p>
            </div>
            <template v-else>
                <p
                    class="mt-6 text-sm leading-relaxed"
                    :class="linked ? 'text-emerald-300' : 'text-slate-300'"
                    role="status"
                >
                    {{
                        linked
                            ? `你的 Discord 帳號已綁定 YouTube 頻道：${authState.youtube?.name}`
                            : "你的 Discord 帳號還沒綁定 YouTube"
                    }}
                </p>

                <div class="mt-6 flex flex-col gap-3">
                    <VaButton
                        class="h-12 rounded-2xl font-semibold tracking-wider text-base shadow-md"
                        color="primary"
                        :loading="starting === primaryProvider"
                        :disabled="starting === secondaryProvider"
                        @click="startLink(primaryProvider)"
                    >
                        {{
                            linked
                                ? "透過 Discord 連結 YouTube"
                                : "透過 Google 授權"
                        }}
                    </VaButton>
                    <VaButton
                        class="h-10 rounded-2xl text-sm font-medium"
                        preset="secondary"
                        border-color="secondary"
                        :loading="starting === secondaryProvider"
                        :disabled="starting === primaryProvider"
                        @click="startLink(secondaryProvider)"
                    >
                        {{
                            linked
                                ? "透過 Google 授權"
                                : "透過 Discord 連結 YouTube"
                        }}
                    </VaButton>
                </div>

                <p
                    v-if="linked"
                    class="mt-4 text-xs leading-relaxed text-slate-400"
                >
                    上面的綁定狀態是登入時讀取的：若您剛在 Discord 綁定或更換了
                    YouTube 頻道，按「透過 Discord 連結 YouTube」會即時重新讀取
                    Discord 連結，或登出後重新登入即可更新此狀態。
                </p>
                <p v-else class="mt-4 text-xs leading-relaxed text-slate-400">
                    也可以先到 Discord 使用者設定 → 連結 頁面綁定您的 YouTube
                    帳號，再回來按「透過 Discord 連結
                    YouTube」完成綁定；上面的綁定狀態是登入時讀取的，重新登入即可更新。
                </p>
                <p
                    v-if="errorMessage"
                    class="mt-3 text-sm text-rose-300"
                    role="alert"
                >
                    {{ errorMessage }}
                </p>
            </template>
        </div>
    </main>
</template>

<script setup lang="ts">
import api from "@composables/axios";
import { classifyAuthError } from "@composables/authCallback";
import { parseTokenFromHash } from "@composables/discordAuth";
import { applyToken, clearSession } from "@/composables/session";
import { onMounted, ref } from "vue";
import { RouterLink, useRouter } from "vue-router";

const router = useRouter();
const errorMessage = ref("");
const isVerifying = ref(false);
// Whether the failure was transient enough that retrying the same token can
// still succeed (network error, 5xx). Only then is the retry button shown and
// the token kept in localStorage.
const canRetry = ref(false);

async function verify(): Promise<void> {
    const token = localStorage.getItem("token");
    if (!token) {
        clearSession();
        canRetry.value = false;
        errorMessage.value = "找不到登入憑證，請重新登入。";
        return;
    }

    isVerifying.value = true;
    try {
        const response = await api.post("/v1/auth/tick", { token });
        applyToken(response.data);
        canRetry.value = false;
        errorMessage.value = "";
        await router.replace("/");
    } catch (error) {
        console.error("Discord login verification failed:", error);
        if (classifyAuthError(error) === "invalid") {
            // The backend rejected the token, so it is not usable.
            clearSession();
            canRetry.value = false;
            errorMessage.value = "登入驗證失敗，請重新登入。";
        } else {
            // Keep the token so retrying (or the nav's renewal tick) can
            // still succeed.
            canRetry.value = true;
            errorMessage.value = "登入驗證暫時失敗，請稍後再試。";
        }
    } finally {
        isVerifying.value = false;
    }
}

onMounted(() => {
    const token = parseTokenFromHash(window.location.hash);
    if (!token) {
        clearSession();
        canRetry.value = false;
        errorMessage.value = "找不到登入憑證，請重新登入。";
        return;
    }

    localStorage.setItem("token", token);
    void verify();
});
</script>

<template>
    <main class="flex min-h-[60vh] items-center justify-center px-4">
        <div
            class="w-full max-w-md rounded-2xl border border-white/10 bg-white/5 p-6 text-center text-slate-100"
        >
            <template v-if="errorMessage">
                <h1 class="text-xl font-bold">登入失敗</h1>
                <p class="mt-2 text-sm text-rose-300">{{ errorMessage }}</p>
                <div class="mt-6 flex items-center justify-center gap-3">
                    <button
                        v-if="canRetry"
                        type="button"
                        class="inline-flex items-center justify-center rounded-2xl bg-sky-500 px-5 py-2.5 text-sm font-semibold text-white transition-colors hover:bg-sky-400 disabled:cursor-not-allowed disabled:opacity-60"
                        :disabled="isVerifying"
                        @click="verify"
                    >
                        重試
                    </button>
                    <RouterLink
                        to="/"
                        class="inline-flex items-center justify-center rounded-2xl bg-sky-500 px-5 py-2.5 text-sm font-semibold text-white transition-colors hover:bg-sky-400"
                    >
                        返回首頁
                    </RouterLink>
                </div>
            </template>
            <template v-else>
                <h1 class="text-xl font-bold">正在登入</h1>
                <p class="mt-2 text-sm text-slate-300">
                    正在驗證您的 Discord 登入，請稍候…
                </p>
            </template>
        </div>
    </main>
</template>

<script setup lang="ts">
import api from "@composables/axios";
import { parseTokenFromHash } from "@composables/discordAuth";
import { useAuthState } from "@/composables/authState";
import { onMounted, ref } from "vue";
import { RouterLink, useRouter } from "vue-router";

const router = useRouter();
const authState = useAuthState();
const errorMessage = ref("");

onMounted(async () => {
    const token = parseTokenFromHash(window.location.hash);
    if (!token) {
        authState.isAuthenticated = false;
        authState.isResolved = true;
        errorMessage.value = "找不到登入憑證，請重新登入。";
        return;
    }

    localStorage.setItem("token", token);
    try {
        const response = await api.post("/api/auth/tick", { token });
        localStorage.setItem("token", response.data);
        authState.isAuthenticated = true;
        authState.isResolved = true;
        await router.replace("/");
    } catch (error) {
        console.error("Discord login verification failed:", error);
        localStorage.removeItem("token");
        authState.isAuthenticated = false;
        authState.isResolved = true;
        errorMessage.value = "登入驗證失敗，請重新登入。";
    }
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
                <RouterLink
                    to="/"
                    class="mt-6 inline-flex items-center justify-center rounded-2xl bg-sky-500 px-5 py-2.5 text-sm font-semibold text-white transition-colors hover:bg-sky-400"
                >
                    返回首頁
                </RouterLink>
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

<script setup lang="ts">
import api from "@composables/axios";
import { BASE_URL } from "@composables/utils";
import { nextTick, onMounted, reactive, ref, watch } from "vue";
import { VaButton, VaIcon, VaModal } from "vuestic-ui";

import { resetAuthState, useAuthState } from "@/composables/authState";
import { applyToken, clearSession } from "@/composables/session";
import { SignInAlt, SignOutAlt } from "@vicons/fa";
import { BrandDiscord } from "@vicons/tabler";
import { useRoute } from "vue-router";

const props = defineProps({
    renderTrigger: {
        type: Boolean,
        default: true,
    },
});

const route = useRoute();
const authState = useAuthState();

const modal = reactive({
    show: false,
    code: false,
    auth: false,
    fail: false,
});

const form = reactive({
    code: "",
});

const isSubmitting = ref(false);
const isFocused = ref(false); // 追蹤輸入框是否聚焦
const clientIP = ref("unknown");

// The element that opened the modal, so focus can return there on close. The
// menu closes before the modal opens, so this element may already be removed
// by the time the modal closes; the navigation menu button is the fallback.
let lastTrigger: HTMLElement | null = null;

function rememberTrigger() {
    const active = document.activeElement;
    lastTrigger = active instanceof HTMLElement ? active : null;
}

function restoreFocus() {
    const target = lastTrigger;
    lastTrigger = null;

    if (target?.isConnected) {
        target.focus();
        return;
    }

    document.querySelector<HTMLElement>('[aria-label="切換導覽選單"]')?.focus();
}

watch(
    () => modal.show,
    async (isOpen) => {
        // 關閉主彈窗且直接切換到驗證碼彈窗時，不還原 focus，交由新彈窗接管。
        if (!isOpen && !modal.code) {
            await nextTick();
            restoreFocus();
        }
    },
);

watch(
    () => modal.code,
    async (isOpen) => {
        if (!isOpen) {
            await nextTick();
            restoreFocus();
        }
    },
);

onMounted(async () => {
    try {
        // 第三方服務（非本站 API）一律使用原生 fetch，
        // 確保水星樂園的 Token 不會被送到外部來源。
        const response = await fetch("https://api.ipify.org?format=json");
        const data = await response.json();
        clientIP.value = data.ip ?? "unknown";
    } catch (error) {
        console.error("Error fetching IP address:", error);
    }
});

function openLoginLogin() {
    rememberTrigger();
    modal.show = true;
    modal.fail = false;
    form.code = ""; // 開啟時清空
}

function openCodeLogin() {
    rememberTrigger();
    modal.show = false;
    modal.code = true;
    modal.fail = false;
    form.code = ""; // 開啟時清空
    isFocused.value = false;
}

function openLogoutModal() {
    // `modal.auth` only flips on the next tick after an OAuth login; the
    // auth state is what the nav menu already keys off, so guard on that.
    if (!authState.isAuthenticated) return;
    rememberTrigger();
    modal.show = true;
}

function loginWithDiscord() {
    window.location.href = `${BASE_URL}/v1/auth/discord/start`;
}

async function authenticate() {
    const trimmed = form.code.trim().toUpperCase();
    if (trimmed.length !== 8) {
        modal.fail = true;
        return;
    }

    isSubmitting.value = true;
    try {
        const response = await api.post("/v1/auth/login", {
            code: trimmed,
            ip: clientIP.value,
        });
        applyToken(response.data);
        modal.auth = true;
        modal.show = false;
        modal.code = false;
        modal.fail = false;
        form.code = "";
    } catch (_) {
        modal.fail = true;
    } finally {
        isSubmitting.value = false;
    }
}

async function logout() {
    const token = localStorage.getItem("token");

    try {
        if (token) {
            await api.post("/v1/auth/logout", { token }, { timeout: 3000 });
        }
    } catch (error) {
        console.error("Error during logout:", error);
    } finally {
        clearSession();
        modal.auth = false;
    }
}

function tick() {
    const token = localStorage.getItem("token");
    if (token == null) {
        modal.auth = false;
        clearSession();
        return;
    }

    api.post("/v1/auth/tick", {
        token,
    })
        .then((response) => {
            applyToken(response.data);
            modal.auth = true;
        })
        .catch((_) => {
            // Keep the token for transient failures, but show the logged-out
            // state until a later tick succeeds.
            modal.auth = false;
            resetAuthState();
        });
}

// On the OAuth callback page the fresh token from the URL hash is verified
// by DiscordCallback; an immediate tick here would race it with the stale
// localStorage token, and the loser would overwrite the fresh login state.
// The renewal interval below still runs on every route.
if (route.path !== "/auth/callback") {
    tick();
}
setInterval(
    () => {
        tick();
    },
    1000 * 60 * 10,
);

defineExpose({ openLoginModal: openLoginLogin, openLogoutModal });
</script>

<template>
    <template v-if="modal.auth">
        <VaButton
            v-if="props.renderTrigger"
            preset="plain"
            aria-label="登出"
            @click="openLogoutModal"
        >
            <VaIcon size="32px">
                <SignOutAlt />
            </VaIcon>
        </VaButton>
        <VaModal
            v-model="modal.show"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="400px"
            aria-label="登出確認"
        >
            <div
                class="flex flex-col items-center p-4 sm:p-5 gap-6 text-slate-800 dark:text-slate-100"
            >
                <!-- 頂部安全警告圖示（柔和紅底） -->
                <div
                    class="w-14 h-14 bg-rose-50 dark:bg-rose-950/30 text-rose-500 dark:text-rose-400 rounded-full flex items-center justify-center shadow-inner"
                >
                    <VaIcon size="24px">
                        <SignOutAlt />
                    </VaIcon>
                </div>

                <!-- 正式標題與說明文字 -->
                <div class="text-center space-y-2">
                    <h3 class="text-2xl font-bold tracking-wide">登出</h3>
                    <p
                        class="text-sm text-slate-500 dark:text-slate-400 leading-relaxed"
                    >
                        您確定要結束目前的登入狀態嗎？<br />
                        為了保護您的資訊安全，請務必在編輯完成後登出。
                    </p>
                </div>

                <!-- 底部正式按鈕列 -->
                <div class="flex w-full gap-3 mt-1">
                    <VaButton
                        class="flex-1 h-12 rounded-2xl font-semibold text-base transition-colors duration-200"
                        preset="secondary"
                        border-color="secondary"
                        @click="modal.show = false"
                    >
                        取消
                    </VaButton>
                    <VaButton
                        class="flex-1 h-12 rounded-2xl font-semibold tracking-wider text-base shadow-md transition-colors duration-200"
                        color="danger"
                        @click="logout"
                    >
                        確認登出
                    </VaButton>
                </div>
            </div>
        </VaModal>
    </template>

    <template v-else>
        <VaButton
            v-if="props.renderTrigger"
            preset="plain"
            aria-label="登入"
            @click="openLoginLogin"
        >
            <VaIcon size="32px">
                <SignInAlt />
            </VaIcon>
        </VaButton>

        <VaModal
            v-model="modal.show"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="440px"
            aria-label="登入"
        >
            <div
                class="flex flex-col items-center p-4 sm:p-5 gap-6 text-slate-100"
            >
                <div class="text-center space-y-2">
                    <h3 class="text-2xl font-bold tracking-wide">
                        Discord 登入
                    </h3>
                    <p class="text-sm text-slate-300">
                        使用您的 Discord 帳號登入水星樂園。
                    </p>
                </div>

                <VaButton
                    class="w-full h-12 rounded-2xl font-semibold tracking-wider shadow-md text-base"
                    color="primary"
                    @click="loginWithDiscord"
                >
                    <span class="inline-flex items-center gap-2">
                        <VaIcon size="small" aria-hidden="true">
                            <BrandDiscord />
                        </VaIcon>
                        <span>使用 Discord 登入</span>
                    </span>
                </VaButton>

                <p class="text-xs text-slate-400">
                    無法登入嗎？
                    <button
                        type="button"
                        class="rounded-sm text-slate-300 underline underline-offset-2 transition-colors duration-200 hover:text-sky-300 focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                        @click="openCodeLogin"
                    >
                        使用驗證碼登入
                    </button>
                </p>
            </div>
        </VaModal>

        <VaModal
            v-model="modal.code"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="440px"
            aria-label="驗證碼登入"
        >
            <div
                class="flex flex-col items-center p-4 sm:p-5 gap-6 text-slate-100"
            >
                <div class="text-center space-y-2">
                    <h3 class="text-2xl font-bold tracking-wide">驗證碼登入</h3>
                    <p
                        id="code-login-description"
                        class="text-sm text-slate-300"
                    >
                        請輸入從 Discord 指令 /auth 取得的 8 位數驗證碼。
                    </p>
                </div>

                <!-- 8 格驗證碼輸入框 -->
                <div class="relative w-full max-w-sm">
                    <input
                        v-model="form.code"
                        type="text"
                        maxlength="8"
                        class="absolute inset-0 w-full h-full opacity-0 cursor-pointer z-10"
                        autocomplete="one-time-code"
                        aria-label="Discord 8 位數驗證碼"
                        aria-describedby="code-login-description"
                        @focus="isFocused = true"
                        @blur="isFocused = false"
                        @input="form.code = form.code.toUpperCase()"
                        @keyup.enter="authenticate"
                    />

                    <div
                        class="grid grid-cols-8 gap-1.5 w-full justify-center"
                        aria-hidden="true"
                    >
                        <div
                            v-for="i in 8"
                            :key="i"
                            :class="[
                                'h-12 rounded-2xl border-2 flex items-center justify-center text-lg font-bold transition-all duration-200 select-none',
                                // 調整驗證碼格子的半透明背景，使其更好地融入玻璃背板
                                isFocused && form.code.length === i - 1
                                    ? 'border-blue-500 ring-4 ring-blue-500/10 scale-105 bg-white/80 dark:bg-slate-900/80'
                                    : form.code.length > i - 1
                                      ? 'border-slate-400 dark:border-slate-500 text-slate-800 dark:text-slate-100 bg-white/50 dark:bg-slate-950/40'
                                      : 'border-slate-200/60 dark:border-slate-800/80 text-slate-300 dark:text-slate-700 bg-white/20 dark:bg-slate-950/20',
                            ]"
                        >
                            <span v-if="form.code[i - 1]">{{
                                form.code[i - 1]
                            }}</span>

                            <div
                                v-else-if="
                                    isFocused && form.code.length === i - 1
                                "
                                class="w-[2px] h-5 bg-blue-500 animate-pulse"
                            ></div>
                        </div>
                    </div>
                </div>

                <div
                    v-if="modal.fail"
                    class="w-full text-center text-sm font-medium text-rose-300 bg-rose-950/40 py-3 px-4 rounded-2xl border border-rose-900/40 backdrop-blur-sm"
                >
                    驗證失敗，請確認驗證碼是否正確或是否已使用、已過期等。
                </div>

                <VaButton
                    class="w-full h-12 rounded-2xl font-semibold tracking-wider shadow-md text-base"
                    color="primary"
                    :loading="isSubmitting"
                    :disabled="isSubmitting || form.code.length !== 8"
                    @click="authenticate"
                >
                    使用驗證碼登入
                </VaButton>
            </div>
        </VaModal>
    </template>
</template>

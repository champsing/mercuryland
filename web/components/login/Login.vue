<script setup lang="ts">
import api from "@composables/axios";
import { BASE_URL } from "@composables/utils";
import { nextTick, reactive, watch } from "vue";
import { VaButton, VaIcon, VaModal } from "vuestic-ui";

import { useAuthState } from "@/composables/authState";
import { SignInAlt, SignOutAlt } from "@vicons/fa";

const props = defineProps({
    renderTrigger: {
        type: Boolean,
        default: true,
    },
});

const modal = reactive({
    show: false,
    auth: false,
});

const authState = useAuthState();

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
        if (!isOpen) {
            await nextTick();
            restoreFocus();
        }
    },
);

function openLoginLogin() {
    rememberTrigger();
    modal.show = true;
}

function openLogoutModal() {
    if (!modal.auth) return;
    rememberTrigger();
    modal.show = true;
}

function loginWithDiscord() {
    window.location.href = `${BASE_URL}/api/auth/discord/start`;
}

async function logout() {
    const token = localStorage.getItem("token");

    try {
        if (token) {
            await api.post("/api/auth/logout", { token }, { timeout: 3000 });
        }
    } catch (error) {
        console.error("Error during logout:", error);
    } finally {
        localStorage.removeItem("token");
        modal.auth = false;
        authState.isAuthenticated = false;
        authState.isResolved = true;
    }
}

function tick() {
    const token = localStorage.getItem("token");
    if (token == null) {
        modal.auth = false;
        authState.isAuthenticated = false;
        authState.isResolved = true;
        return;
    }

    api.post("/api/auth/tick", {
        token,
    })
        .then((response) => {
            localStorage.setItem("token", response.data);
            modal.auth = true;
            authState.isAuthenticated = true;
        })
        .catch((_) => {
            modal.auth = false;
            authState.isAuthenticated = false;
        })
        .finally(() => {
            authState.isResolved = true;
        });
}

tick();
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
            aria-label="Discord 登入"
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
                    使用 Discord 登入
                </VaButton>
            </div>
        </VaModal>
    </template>
</template>

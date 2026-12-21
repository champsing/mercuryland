<script setup lang="ts">
import {
    amountClass,
    formatTransactionTime,
    transactionLabel,
    type ProfileTransaction,
} from "@composables/profile";
import { computed } from "vue";
import { VaIcon } from "vuestic-ui";

const props = defineProps<{
    items: ProfileTransaction[];
    /** Full row count reported by the API's `X-Total-Count`. */
    total: number;
    /** Whether the next page is being fetched. */
    loading: boolean;
    /** Load-more failure message shown above the footer. */
    error: string;
    /** When `true`, render without the card shell and h2 heading so the list
     *  can be embedded inside another card (e.g. the shop card's 交易紀錄
     *  tab). Defaults to `false` for the standalone rendering. */
    embedded?: boolean;
}>();

const emit = defineEmits<{
    (e: "load-more"): void;
}>();

const hasMore = computed(() => props.items.length < props.total);
const wrapperClass = computed(() =>
    props.embedded
        ? "flex flex-col"
        : "flex flex-col rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100",
);
</script>

<template>
    <component
        :is="embedded ? 'div' : 'section'"
        :class="wrapperClass"
        :aria-label="embedded ? undefined : '交易紀錄'"
    >
        <h2 v-if="!embedded" class="text-lg font-semibold">交易紀錄</h2>

        <div
            v-if="!items.length"
            class="flex flex-col items-center gap-2 py-6 text-center"
            role="status"
        >
            <VaIcon
                name="receipt_long"
                size="large"
                aria-hidden="true"
                class="text-zinc-600"
            />
            <p class="text-sm text-slate-200">尚無交易紀錄</p>
            <p class="text-xs text-zinc-500">
                在 YouTube 直播聊天室留言即可累積水星幣
            </p>
        </div>
        <ul v-else class="mt-2 divide-y divide-white/5">
            <li
                v-for="item in items"
                :key="item.id"
                class="flex items-center justify-between gap-4 rounded-lg px-2 py-2.5 transition-colors hover:bg-white/5"
            >
                <div class="min-w-0">
                    <p class="truncate text-sm text-slate-200">
                        {{ transactionLabel(item.action) }}
                    </p>
                    <p class="mt-0.5 text-xs text-zinc-500">
                        {{ formatTransactionTime(item.created_at) }}
                    </p>
                </div>
                <div class="shrink-0 text-right">
                    <p
                        class="text-sm font-semibold tabular-nums"
                        :class="amountClass(item.amount)"
                    >
                        {{ item.amount > 0 ? "+" : ""
                        }}{{ item.amount.toLocaleString() }}
                    </p>
                    <p class="mt-0.5 text-xs tabular-nums text-zinc-500">
                        餘額 {{ item.balance.toLocaleString() }}
                    </p>
                </div>
            </li>
        </ul>

        <p v-if="error" class="mt-3 text-sm text-rose-300" role="alert">
            {{ error }}
        </p>
        <button
            v-if="hasMore"
            type="button"
            class="mt-4 inline-flex items-center justify-center gap-2 self-center rounded-full border border-white/10 bg-white/5 px-4 py-2 text-sm font-medium text-zinc-300 transition-colors hover:bg-white/10 hover:text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
            :disabled="loading"
            @click="emit('load-more')"
        >
            {{ loading ? "載入中…" : "載入更多" }}
        </button>
        <p class="mt-3 text-xs text-zinc-500">交易記錄自本功能上線起累計</p>
    </component>
</template>

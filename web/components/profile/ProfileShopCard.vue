<script setup lang="ts">
import boosterArt from "@assets/shop/booster.webp";
import overtimeArt from "@assets/shop/overtime.webp";
import type { ProfileTransaction } from "@composables/profile";
import { ref } from "vue";
import ProfileTransactionsCard from "./ProfileTransactionsCard.vue";

defineProps<{
    items: ProfileTransaction[];
    /** Full row count reported by the API's `X-Total-Count`. */
    total: number;
    /** Whether the next page is being fetched. */
    loading: boolean;
    /** Load-more failure message shown above the footer. */
    error: string;
}>();

const emit = defineEmits<{
    (e: "load-more"): void;
}>();

type ShopTab = "products" | "transactions";
const tab = ref<ShopTab>("products");
</script>

<template>
    <section
        class="flex flex-col rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        aria-label="商店"
    >
        <div class="flex flex-wrap items-center justify-between gap-3">
            <h2 class="text-lg font-semibold">商店</h2>
            <div
                class="inline-flex rounded-full border border-white/10 bg-zinc-900/50 p-0.5"
                role="tablist"
                aria-label="商店分頁"
            >
                <button
                    type="button"
                    role="tab"
                    :aria-pressed="tab === 'products'"
                    :aria-selected="tab === 'products'"
                    class="rounded-full px-4 py-1.5 text-sm font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                    :class="
                        tab === 'products'
                            ? 'bg-[#5bc6a1] text-zinc-900'
                            : 'text-zinc-400 hover:text-slate-100'
                    "
                    @click="tab = 'products'"
                >
                    商品
                </button>
                <button
                    type="button"
                    role="tab"
                    :aria-pressed="tab === 'transactions'"
                    :aria-selected="tab === 'transactions'"
                    class="rounded-full px-4 py-1.5 text-sm font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                    :class="
                        tab === 'transactions'
                            ? 'bg-[#5bc6a1] text-zinc-900'
                            : 'text-zinc-400 hover:text-slate-100'
                    "
                    @click="tab = 'transactions'"
                >
                    交易紀錄
                </button>
            </div>
        </div>

        <div v-show="tab === 'products'" class="mt-5 grid gap-4 sm:grid-cols-2">
            <article
                class="flex flex-col gap-3 rounded-2xl border border-white/10 bg-white/5 p-4"
            >
                <img
                    :src="boosterArt"
                    alt="加倍卡"
                    class="mx-auto h-32 w-32 object-contain"
                />
                <h3 class="text-base font-semibold text-slate-100">加倍卡</h3>
                <p class="text-sm leading-relaxed text-zinc-400">
                    購買懲罰加倍卡，使用後可將懲罰在轉盤上的機率加倍。
                </p>
                <p class="text-lg font-bold text-[#5bc6a1]">50–6400 幣</p>
                <p class="text-xs leading-relaxed text-zinc-500">
                    倍率 x2–x8，透過 Discord 指令
                    <span class="font-mono">/purchase booster</span> 購買
                </p>
            </article>
            <article
                class="flex flex-col gap-3 rounded-2xl border border-white/10 bg-white/5 p-4"
            >
                <img
                    :src="overtimeArt"
                    alt="加班台時數卡"
                    class="mx-auto h-32 w-32 object-contain"
                />
                <h3 class="text-base font-semibold text-slate-100">
                    加班台時數卡
                </h3>
                <p class="text-sm leading-relaxed text-zinc-400">
                    購買加班台時數卡，可以增加惡靈剩餘的加班台時數。
                </p>
                <p class="text-lg font-bold text-[#5bc6a1]">1000 幣／小時</p>
                <p class="text-xs leading-relaxed text-zinc-500">
                    透過 Discord 指令
                    <span class="font-mono">/purchase overtime</span> 購買
                </p>
            </article>
        </div>

        <div v-show="tab === 'transactions'" class="mt-5">
            <ProfileTransactionsCard
                embedded
                :items="items"
                :total="total"
                :loading="loading"
                :error="error"
                @load-more="emit('load-more')"
            />
        </div>
    </section>
</template>

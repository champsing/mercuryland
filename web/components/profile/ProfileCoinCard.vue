<script setup lang="ts">
defineProps<{ coin: number; sponsor: boolean }>();

/** The three chat-based earn rates. `base` is the regular rate and `sponsor`
 *  is the 頻道會員 rate shown alongside it. */
const earnRows: { label: string; base: number; sponsor: number }[] = [
    { label: "每則聊天訊息", base: 1, sponsor: 2 },
    { label: "每日首訊", base: 10, sponsor: 20 },
    { label: "每日上限", base: 50, sponsor: 100 },
];
</script>

<template>
    <section
        class="flex flex-col rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        aria-label="水星幣"
    >
        <h2 class="text-lg font-semibold">水星幣</h2>
        <p
            class="mt-2 text-4xl font-bold tabular-nums tracking-wide text-[#5bc6a1]"
            aria-label="目前餘額"
        >
            {{ coin.toLocaleString() }}
        </p>
        <ul class="mt-4 space-y-1.5">
            <li
                v-for="row in earnRows"
                :key="row.label"
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">{{ row.label }}</span>
                <!-- Sponsor (頻道會員): the viewer's own rate is the sponsor
                     value, so the base is struck through and the sponsor
                     value becomes the emphasized brand-green number. -->
                <template v-if="sponsor">
                    <span
                        class="flex flex-wrap items-center justify-end gap-x-2"
                    >
                        <span
                            class="text-sm line-through text-zinc-500 tabular-nums"
                            >{{ row.base }}</span
                        >
                        <span class="text-sm font-medium text-zinc-200">
                            <span class="text-[#5bc6a1] tabular-nums">{{
                                row.sponsor
                            }}</span>
                            幣
                        </span>
                        <span
                            class="inline-flex items-center rounded-full border border-emerald-400/30 bg-emerald-400/10 px-2 py-0.5 text-[10px] font-medium leading-none text-emerald-300"
                            >贊助者</span
                        >
                    </span>
                </template>
                <!-- Non-sponsor: keep the original layout with the 「贊助者」
                     hint shown as secondary text. -->
                <template v-else>
                    <span
                        class="flex flex-wrap items-baseline justify-end gap-x-2"
                    >
                        <span class="text-sm font-medium text-zinc-200">
                            <span class="text-[#5bc6a1] tabular-nums">{{
                                row.base
                            }}</span>
                            幣
                        </span>
                        <span class="text-xs text-zinc-500"
                            >贊助者 {{ row.sponsor }} 幣</span
                        >
                    </span>
                </template>
            </li>
        </ul>
        <p class="mt-4 text-xs leading-relaxed text-zinc-500">
            在 YouTube 直播聊天室留言即可賺幣，並可在 Discord 使用
            <span class="font-mono">/purchase</span>
            指令花幣。
        </p>
    </section>
</template>

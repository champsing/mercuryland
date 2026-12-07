import DOMPurify from "dompurify";

/**
 * Hosts the penalty editor can embed:
 * - YouTube iframes (`edit/add/Youtube.vue`)
 * - Steam widgets (`edit/add/Steam.vue`)
 *
 * Add the new host here when another embed source is introduced.
 */
const ALLOWED_IFRAME_HOSTS = new Set([
    "www.youtube.com",
    "youtube.com",
    "store.steampowered.com",
]);

DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    if (node.tagName === "IFRAME") {
        const src = node.getAttribute("src") ?? "";
        let url: URL;
        try {
            url = new URL(src, window.location.origin);
        } catch {
            node.remove();
            return;
        }

        if (
            url.protocol !== "https:" ||
            !ALLOWED_IFRAME_HOSTS.has(url.hostname)
        ) {
            node.remove();
        }
    }

    if (node.tagName === "A" && node.getAttribute("target") === "_blank") {
        node.setAttribute("rel", "noopener noreferrer");
    }
});

/**
 * Sanitize stored penalty-detail HTML before rendering it with `v-html`.
 *
 * Keeps the tags/attributes the penalty editor emits, but strips scripts,
 * event handlers, unsafe URL schemes, non-editor iframe hosts, and
 * form/style elements.
 */
export function sanitizeDetailHtml(html: string | null | undefined): string {
    if (!html) return "";

    return DOMPurify.sanitize(html, {
        ADD_TAGS: ["iframe"],
        ADD_ATTR: [
            "allow",
            "allowfullscreen",
            "frameborder",
            "scrolling",
            // Not in DOMPurify's default allowlist; the hook hardens it below.
            "target",
        ],
        FORBID_TAGS: [
            "style",
            "form",
            "input",
            "textarea",
            "select",
            "option",
            "base",
            "link",
            "meta",
        ],
        FORBID_ATTR: ["srcdoc"],
    });
}

import { useToast } from "vuestic-ui";

export const BASE_URL = import.meta.env.PROD
    ? "https://api.mercuryland.pp.ua"
    : "http://127.0.0.1:8080";

export function openLinks(links: Array<string>) {
    for (let i = 0; i < links.length; i++) {
        window.open(links[i], "_blank", "noopener noreferrer");
    }
}

export function formatDate(date: Date): string {
    let year = date.getFullYear();
    let month = date.getMonth() + 1;
    let day = date.getDate();
    if (month >= 10) {
        if (day >= 10) return `${year}-${month}-${day}`;
        else return `${year}-${month}-0${day}`;
    } else {
        if (day >= 10) return `${year}-0${month}-${day}`;
        else return `${year}-0${month}-0${day}`;
    }
}

export function parseDate(text): Date {
    const [year, month, day] = text.split("-");
    return new Date(year, month - 1, day);
}

export function backToTop() {
    // On the welcome page the snap-container owns the scroll, not window.
    // On mobile the snap container is display:none (stacked layout), so
    // fall back to window scroll — otherwise scrollTo on a hidden element
    // is a no-op and returning to top breaks.
    const snap = document.querySelector(".welcome-snap-container");
    if (snap) {
        let hidden = false;
        try {
            hidden = getComputedStyle(snap).display === "none";
        } catch {
            // getComputedStyle throws on non-Element values (e.g. test mocks);
            // treat it as the real scroll owner.
            hidden = false;
        }
        if (!hidden) {
            // Smooth scrolling comes from CSS scroll-behavior, which honours
            // prefers-reduced-motion; passing behavior here would override it.
            snap.scrollTo({ top: 0 });
            return;
        }
    }
    window.scrollTo({ top: 0 });
}

export async function copyToClipboard(text: string) {
    try {
        await navigator.clipboard.writeText(text);
        useToast().init({
            duration: 2000,
            message: "已複製",
        });
    } catch (err) {
        console.error("Failed to copy: ", err);
    }
}

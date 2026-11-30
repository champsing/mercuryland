import { readFileSync } from "node:fs";
import { resolve } from "path";
import { defineConfig } from "vite";
import { fileURLToPath, URL } from "url";
import vue from "@vitejs/plugin-vue";

/** Build identifier shown in `<head>` and the settings/about views. */
const pkg = JSON.parse(
    readFileSync(resolve(__dirname, "package.json"), "utf8"),
) as { version: string };

/**
 * The build's UNIX timestamp in seconds. Unlike a git hash it is available in
 * every build environment (including Docker contexts without `.git`) and gives
 * each build a fresh serial.
 */
function buildSerial(): string {
    return String(Math.floor(Date.now() / 1000));
}

function utc8BuildDate(now: Date): string {
    // Match the audit logs: the build date is always UTC+8, independent of the
    // machine/CI timezone.
    const shifted = new Date(now.getTime() + 8 * 60 * 60 * 1000);
    return [
        shifted.getUTCFullYear(),
        String(shifted.getUTCMonth() + 1).padStart(2, "0"),
        String(shifted.getUTCDate()).padStart(2, "0"),
    ].join("");
}

/**
 * The frontend iterates faster than the backend release cadence, so every
 * build carries `<package version>-<YYYYMMDD UTC+8>+<UNIX build timestamp>`.
 */
const appVersion = `${pkg.version}-${utc8BuildDate(new Date())}+${buildSerial()}`;

function appVersionPlugin() {
    return {
        name: "app-version",
        transformIndexHtml(html: string) {
            return html.replaceAll("__APP_VERSION__", appVersion);
        },
    };
}

// https://vitejs.dev/config/
export default defineConfig({
    plugins: [vue(), appVersionPlugin()],
    css: {
        preprocessorOptions: {
            scss: {
                api: "modern-compiler",
            },
        },
    },
    build: {
        rollupOptions: {
            input: {
                index: resolve(__dirname, "index.html"),
            },
            output: {
                manualChunks(id) {
                    if (id.indexOf("node_modules") != -1) {
                        return id
                            .toString()
                            .split("node_modules/")[1]
                            .split("/")[0]
                            .toString();
                    }
                },
            },
        },
    },
    resolve: {
        alias: {
            "@": fileURLToPath(new URL("./web", import.meta.url)),
            "@assets": fileURLToPath(new URL("./web/assets", import.meta.url)),
            "@styles": fileURLToPath(new URL("./styles", import.meta.url)),
            "@components": fileURLToPath(
                new URL("./web/components", import.meta.url),
            ),
            "@composables": fileURLToPath(
                new URL("./web/composables", import.meta.url),
            ),
        },
    },
    esbuild: {
        supported: {
            "top-level-await": true, //browsers can handle top-level-await features
        },
    },
});

import { reactive } from "vue";

/** The YouTube connection embedded in the login JWT claims. */
export type YoutubeConnection = {
    id: string;
    name: string;
};

type AuthState = {
    isAuthenticated: boolean;
    /** Whether the initial token check (auth tick) has finished. */
    isResolved: boolean;
    /** Whether the token carries the admin claim. */
    admin: boolean;
    /** Discord display name at login time (empty when unknown). */
    username: string;
    /** Discord avatar CDN URL resolved from the token claims. */
    avatarUrl: string | null;
    /** The YouTube connection bound at login time, if any. */
    youtube: YoutubeConnection | null;
};

const state = reactive<AuthState>({
    isAuthenticated: false,
    isResolved: false,
    admin: false,
    username: "",
    avatarUrl: null,
    youtube: null,
});

/** Reset every session field to the logged-out defaults. The token itself is
 *  left in `localStorage` — use `clearSession()` in `session.ts` when it
 *  should be dropped as well. */
export function resetAuthState(): void {
    state.isAuthenticated = false;
    state.isResolved = true;
    state.admin = false;
    state.username = "";
    state.avatarUrl = null;
    state.youtube = null;
}

export function useAuthState(): AuthState {
    return state;
}

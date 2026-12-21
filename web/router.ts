import Contact from "@components/contact/Contact.vue";
import DiscordCallback from "@components/login/DiscordCallback.vue";
import LinkResult from "@components/link/LinkResult.vue";
import NotFound from "@components/NotFound.vue";
import Penalty from "@components/penalty/Penalty.vue";
import Profile from "@components/profile/Profile.vue";
import Server from "@components/server/Server.vue";
import Vod from "@components/vod/Vod.vue";
import {
    createRouter,
    createWebHistory,
    type RouteRecordRaw,
} from "vue-router";
import Privacy from "./components/law/Privacy.vue";
import ToS from "./components/law/ToS.vue";
import Leaderboard from "./components/Leaderboard.vue";
import Audit from "./components/setting/Audit.vue";
import Setting from "./components/setting/Setting.vue";
import Welcome from "./components/welcome/Welcome.vue";
import Wheel from "./components/wheel/Wheel.vue";

const routes: RouteRecordRaw[] = [
    { path: "/", component: Welcome },
    { path: "/server", component: Server },
    { path: "/vod", component: Vod },
    { path: "/penalty", component: Penalty },
    { path: "/contact", component: Contact },
    { path: "/wheel", component: Wheel },
    { path: "/tos", component: ToS },
    { path: "/privacy", component: Privacy },
    { path: "/leaderboard", component: Leaderboard },
    { path: "/profile", component: Profile },
    // /link/result must be matched before /link so it is not swallowed by the
    // redirect below.
    { path: "/link/result", component: LinkResult },
    // Binding now lives on /profile via the bind modal; old bookmarks keep
    // working (same pattern as the /setting → /settings redirect).
    { path: "/link", redirect: "/profile" },
    { path: "/settings", component: Setting },
    { path: "/settings/audit", component: Audit },
    { path: "/auth/callback", component: DiscordCallback },
    // Old links/bookmarks keep working after the settings path changed.
    { path: "/setting", redirect: "/settings" },
    // Anything else gets the 404 page instead of a blank router-view.
    { path: "/:pathMatch(.*)*", component: NotFound },
];

const router = createRouter({
    history: createWebHistory(),
    routes,
});

export default router;

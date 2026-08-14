import { createRouter, createWebHashHistory } from "vue-router";

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", redirect: "/encrypt-file" },
    { path: "/encrypt-file", name: "EncryptFile", component: () => import("./views/EncryptFileView.vue") },
    { path: "/encrypt-folder", name: "EncryptFolder", component: () => import("./views/EncryptFolderView.vue") },
    { path: "/decrypt", name: "Decrypt", component: () => import("./views/DecryptView.vue") },
    { path: "/history", name: "History", component: () => import("./views/HistoryView.vue") },
    { path: "/settings", name: "Settings", component: () => import("./views/SettingsView.vue") },
  ],
});

export default router;
